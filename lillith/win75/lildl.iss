// ---------------------------------------------------------------------------
// Lillith one-file setup: find, verify and (if needed) download the data
// slices (<exe name>-N.bin) that Inno's DiskSpanning looks for next to the exe.
//
// Lookup per slice: 1) next to the exe  2) %USERPROFILE%\Downloads
//                   3) download from the GitHub release (private repo, token).
// Every slice is checked against the SHA-256 compiled into this exe; a slice
// with a wrong hash is never used.
// Token: GH_TOKEN / GITHUB_TOKEN env, else `gh auth token`, else a masked
// wizard page. It lives only in memory: never logged, never written to disk.
// Downloads use WinHTTP directly (custom headers, no auto-redirect, HTTP Range
// resume into <slice>.part, retries).
//
// Needs these ISPP defines from the including script:
//   GhOwner GhRepo GhTag SliceCount  Slice<N>Name Slice<N>Hash Slice<N>Size
// ---------------------------------------------------------------------------

const
  WINHTTP_FLAG_SECURE = $00800000;
  WINHTTP_QUERY_STATUS_CODE = 19;
  WINHTTP_QUERY_LOCATION = 33;
  WINHTTP_OPTION_DISABLE_FEATURE = 63;
  WINHTTP_DISABLE_REDIRECTS = 2;
  DL_CHUNK = 262144;
  DL_ATTEMPTS = 8;

type
  TSliceInfo = record
    Name: String;   // asset name on the release
    Hash: String;   // lowercase sha256
    Size: Int64;
    Ok: Boolean;
  end;

var
  Slices: array of TSliceInfo;
  SliceDir, SlicePrefix: String;
  GhToken, AssetsJson, AssetsJsonTagPos: String;
  TokenPage: TInputQueryWizardPage;
  TokenPageNeeded, TokenChecked: Boolean;
  DlPage: TOutputProgressWizardPage;
  DlStopButton: TNewButton;
  DlStop: Boolean;
  DlLastUi: Cardinal;

function WinHttpOpen(Agent: String; AccessType: Cardinal; Proxy, Bypass: Longint; Flags: Cardinal): Longint;
  external 'WinHttpOpen@winhttp.dll stdcall';
function WinHttpConnect(hSession: Longint; Server: String; Port: Cardinal; Reserved: Cardinal): Longint;
  external 'WinHttpConnect@winhttp.dll stdcall';
function WinHttpOpenRequest(hConnect: Longint; Verb, ObjectName: String; Version, Referrer, AcceptTypes: Longint; Flags: Cardinal): Longint;
  external 'WinHttpOpenRequest@winhttp.dll stdcall';
function WinHttpSetOption(h: Longint; Option: Cardinal; var Buffer: Cardinal; Len: Cardinal): Boolean;
  external 'WinHttpSetOption@winhttp.dll stdcall';
function WinHttpSetTimeouts(h: Longint; ResolveT, ConnectT, SendT, ReceiveT: Integer): Boolean;
  external 'WinHttpSetTimeouts@winhttp.dll stdcall';
function WinHttpSendRequest(h: Longint; Headers: String; HeadersLen: Cardinal; Optional: Longint; OptionalLen, TotalLen: Cardinal; Context: Longint): Boolean;
  external 'WinHttpSendRequest@winhttp.dll stdcall';
function WinHttpReceiveResponse(h: Longint; Reserved: Longint): Boolean;
  external 'WinHttpReceiveResponse@winhttp.dll stdcall';
function WinHttpQueryHeaders(h: Longint; InfoLevel: Cardinal; Name: Longint; Buffer: String; var BufLen: Cardinal; Index: Longint): Boolean;
  external 'WinHttpQueryHeaders@winhttp.dll stdcall';
function WinHttpReadData(h: Longint; Buffer: AnsiString; ToRead: Cardinal; var BytesRead: Cardinal): Boolean;
  external 'WinHttpReadData@winhttp.dll stdcall';
function WinHttpCloseHandle(h: Longint): Boolean;
  external 'WinHttpCloseHandle@winhttp.dll stdcall';
function CreateHardLink(NewName, Existing: String; Sec: Longint): Boolean;
  external 'CreateHardLinkW@kernel32.dll stdcall';
function GetTickCount: Cardinal;
  external 'GetTickCount@kernel32.dll stdcall';

#include "slices-init.iss"

function SliceTarget(I: Integer): String;
begin
  Result := AddBackslash(SliceDir) + SlicePrefix + '-' + IntToStr(I + 1) + '.bin';
end;

function ExpandEnvironmentStrings(Src: String; Dst: String; Size: Cardinal): Cardinal;
  external 'ExpandEnvironmentStringsW@kernel32.dll stdcall';

// The Downloads known folder (may be moved, e.g. to D:), else %USERPROFILE%\Downloads.
function DownloadsDir(): String;
var V, Buf: String; N: Cardinal;
begin
  Result := AddBackslash(GetEnv('USERPROFILE')) + 'Downloads';
  if RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders',
     '{374DE290-123F-4565-9164-39C4925E467B}', V) and (Trim(V) <> '') then begin
    Buf := StringOfChar(' ', 1024);
    N := ExpandEnvironmentStrings(V, Buf, 1024);
    if (N > 1) and (N <= 1024) then V := Copy(Buf, 1, N - 1);
    if DirExists(V) then Result := RemoveBackslashUnlessRoot(V);
  end;
end;

function DefaultDownloadsDir(): String;
begin
  Result := AddBackslash(GetEnv('USERPROFILE')) + 'Downloads';
end;

function FileSize64(const F: String): Int64;
var R: TFindRec;
begin
  Result := -1;
  if FindFirst(F, R) then begin
    Result := Int64(R.SizeHigh) * 4294967296 + R.SizeLow;
    FindClose(R);
  end;
end;

function DirWritable(const D: String): Boolean;
var P: String;
begin
  P := AddBackslash(D) + '.lillith-setup-write-test';
  Result := SaveStringToFile(P, 'x', False);
  if Result then DeleteFile(P);
end;

function SameText2(const A, B: String): Boolean;
begin
  Result := CompareText(A, B) = 0;
end;

procedure UiTick(const Msg1, Msg2: String; Pos, Max: Int64);
begin
  if DlPage = nil then exit;
  DlPage.SetText(Msg1, Msg2);
  if Max > 0 then
    DlPage.SetProgress(Integer(Pos div 65536), Integer(Max div 65536))
  else
    DlPage.SetProgress(0, 0);
end;

// ---------------------------------------------------------------- WinHTTP --

// One HTTPS GET. OutFile='' -> body into Body (small responses only).
// OutFile<>'' -> appended (206) or rewritten (200) into OutFile.
// Never logs Headers (they may carry the token).
function HttpGet(const Url, Headers: String; NoRedirect: Boolean; const OutFile: String;
  BaseDone, Total: Int64; const Label1: String; var Status: Integer; var Location, Body, Err: String): Boolean;
var
  Host, Obj, S, Buf: String;
  ABuf: AnsiString;
  P: Integer;
  hS, hC, hR: Longint;
  Opt, L, Got: Cardinal;
  Strm: TFileStream;
  Done: Int64;
begin
  Result := False; Status := 0; Location := ''; Body := ''; Err := '';
  if Pos('https://', Lowercase(Url)) <> 1 then begin Err := 'not an https URL'; exit; end;
  S := Copy(Url, 9, Length(Url));
  P := Pos('/', S);
  if P = 0 then begin Host := S; Obj := '/'; end
  else begin Host := Copy(S, 1, P - 1); Obj := Copy(S, P, Length(S)); end;
  hS := WinHttpOpen('Lillith-Setup/1.0', 4, 0, 0, 0);   // automatic proxy (8.1+)
  if hS = 0 then hS := WinHttpOpen('Lillith-Setup/1.0', 0, 0, 0, 0);
  if hS = 0 then begin Err := 'WinHTTP unavailable (' + IntToStr(DLLGetLastError) + ')'; exit; end;
  hC := 0; hR := 0; Strm := nil;
  try
    hC := WinHttpConnect(hS, Host, 443, 0);
    if hC = 0 then begin Err := 'cannot reach ' + Host + ' (' + IntToStr(DLLGetLastError) + ')'; exit; end;
    hR := WinHttpOpenRequest(hC, 'GET', Obj, 0, 0, 0, WINHTTP_FLAG_SECURE);
    if hR = 0 then begin Err := 'request failed (' + IntToStr(DLLGetLastError) + ')'; exit; end;
    WinHttpSetTimeouts(hR, 30000, 30000, 30000, 90000);
    if NoRedirect then begin
      Opt := WINHTTP_DISABLE_REDIRECTS;
      WinHttpSetOption(hR, WINHTTP_OPTION_DISABLE_FEATURE, Opt, 4);
    end;
    if not WinHttpSendRequest(hR, Headers, Length(Headers), 0, 0, 0, 0) then begin
      Err := 'could not connect to ' + Host + ' (error ' + IntToStr(DLLGetLastError) + ')'; exit; end;
    if not WinHttpReceiveResponse(hR, 0) then begin
      Err := 'no answer from ' + Host + ' (error ' + IntToStr(DLLGetLastError) + ')'; exit; end;
    Buf := StringOfChar(' ', 64); L := 128;
    if WinHttpQueryHeaders(hR, WINHTTP_QUERY_STATUS_CODE, 0, Buf, L, 0) then
      Status := StrToIntDef(Trim(Copy(Buf, 1, L div 2)), 0);
    if (Status >= 300) and (Status < 400) then begin
      Buf := StringOfChar(' ', 4096); L := 8192;
      if WinHttpQueryHeaders(hR, WINHTTP_QUERY_LOCATION, 0, Buf, L, 0) then
        Location := Copy(Buf, 1, L div 2);
      Result := True;
      exit;
    end;
    if (OutFile <> '') and ((Status = 200) or (Status = 206)) then begin
      if (Status = 206) and FileExists(OutFile) then begin
        Strm := TFileStream.Create(OutFile, fmOpenReadWrite);
        Strm.Seek(0, soFromEnd);
      end else begin
        Strm := TFileStream.Create(OutFile, fmCreate);
        BaseDone := 0;
      end;
    end;
    Done := 0;
    repeat
      ABuf := StringOfChar(#0, DL_CHUNK);
      Got := 0;
      if not WinHttpReadData(hR, ABuf, DL_CHUNK, Got) then begin
        Err := 'connection dropped (error ' + IntToStr(DLLGetLastError) + ')'; exit; end;
      if Got > 0 then begin
        if Strm <> nil then Strm.WriteBuffer(ABuf, Got)
        else if Length(Body) < 20000000 then Body := Body + Copy(ABuf, 1, Got);
        Done := Done + Got;
        if (Strm <> nil) and (GetTickCount - DlLastUi > 250) then begin
          DlLastUi := GetTickCount;
          UiTick(Label1, IntToStr((BaseDone + Done) div 1048576) + ' of ' + IntToStr(Total div 1048576) + ' MB', BaseDone + Done, Total);
          if DlStop then begin Err := 'stopped'; exit; end;
        end;
      end;
    until Got = 0;
    Result := True;
  finally
    if Strm <> nil then Strm.Free;
    if hR <> 0 then WinHttpCloseHandle(hR);
    if hC <> 0 then WinHttpCloseHandle(hC);
    WinHttpCloseHandle(hS);
  end;
end;

function ApiHeaders(const Accept: String): String;
begin
  Result := 'Accept: ' + Accept + #13#10 + 'X-GitHub-Api-Version: 2022-11-28' + #13#10;
  if GhToken <> '' then Result := Result + 'Authorization: Bearer ' + GhToken + #13#10;
end;

// --------------------------------------------------------------- release --

// Loads the release JSON. Returns '' on success, else a message for Ko.
function LoadRelease(): String;
var St: Integer; Loc, Body, Err: String;
begin
  Result := '';
  if AssetsJson <> '' then exit;
  if not HttpGet('https://api.github.com/repos/{#GhOwner}/{#GhRepo}/releases/tags/{#GhTag}',
     ApiHeaders('application/vnd.github+json'), False, '', 0, 0, '', St, Loc, Body, Err) then begin
    Result := 'Couldn''t reach GitHub: ' + Err + '.' + #13#10 + 'Check your internet connection and try again.';
    exit;
  end;
  Log('GitHub release lookup: HTTP ' + IntToStr(St));
  if St = 404 then begin
    // Draft releases only show up in the list (and only for accounts with write access).
    if HttpGet('https://api.github.com/repos/{#GhOwner}/{#GhRepo}/releases?per_page=100',
       ApiHeaders('application/vnd.github+json'), False, '', 0, 0, '', St, Loc, Body, Err) and (St = 200) then begin
      if Pos('"tag_name":"{#GhTag}"', Body) > 0 then begin
        AssetsJsonTagPos := '"tag_name":"{#GhTag}"';
        AssetsJson := Body;
        exit;
      end;
      St := 404;
    end;
  end;
  if St = 200 then begin AssetsJson := Body; AssetsJsonTagPos := ''; exit; end;
  if St = 401 then
    Result := 'GitHub didn''t accept the token (HTTP 401). It may be mistyped, expired or revoked.'
  else if (St = 403) or (St = 404) then
    Result := 'The token works, but it can''t see the Lillith release (HTTP ' + IntToStr(St) + ').' + #13#10 +
      'Give it read access to the kokannadian-killa/Lillith-Desktop-Avatar repository (Contents: Read-only).'
  else
    Result := 'GitHub answered HTTP ' + IntToStr(St) + ' for the release {#GhTag}. Try again in a minute.';
end;

function AssetApiUrl(const Name: String): String;
var Json, Key, Digits: String; P, Q, Lo: Integer;
begin
  Result := '';
  Json := AssetsJson;
  Lo := 1;
  if AssetsJsonTagPos <> '' then begin
    P := Pos(AssetsJsonTagPos, Json);
    if P = 0 then exit;
    Json := Copy(Json, P, Length(Json));
    Q := Pos('"tag_name":', Copy(Json, 2, Length(Json)));
    if Q > 0 then Json := Copy(Json, 1, Q);
  end;
  P := Pos('"' + Name + '"', Json);
  if P = 0 then exit;
  Key := '/releases/assets/';
  // nearest asset url before the name field
  Q := P;
  while Q > Lo do begin
    if Copy(Json, Q, Length(Key)) = Key then break;
    Q := Q - 1;
  end;
  if Q <= Lo then exit;
  Q := Q + Length(Key);
  Digits := '';
  while (Q <= Length(Json)) and (Json[Q] >= '0') and (Json[Q] <= '9') do begin
    Digits := Digits + Json[Q]; Q := Q + 1;
  end;
  if Digits <> '' then
    Result := 'https://api.github.com/repos/{#GhOwner}/{#GhRepo}/releases/assets/' + Digits;
end;

// Resolve a slice to a short-lived signed download URL (no token needed for
// it). Falls back to the API URL itself (token sent) if no redirect comes.
function ResolveSlice(I: Integer; var DlUrl, DlHeaders, Msg: String): Boolean;
var Api, Loc, Body, Err: String; St: Integer;
begin
  Result := False;
  Msg := LoadRelease();
  if Msg <> '' then exit;
  Api := AssetApiUrl(Slices[I].Name);
  if Api = '' then begin
    Msg := Slices[I].Name + ' isn''t on the GitHub release {#GhTag}.'; exit; end;
  if not HttpGet(Api, ApiHeaders('application/octet-stream') + 'Range: bytes=0-0' + #13#10,
     True, '', 0, 0, '', St, Loc, Body, Err) then begin
    Msg := 'Couldn''t reach GitHub: ' + Err; exit; end;
  Log(Format('Asset %s: HTTP %d, redirect %d', [Slices[I].Name, St, Ord(Loc <> '')]));
  if Loc <> '' then begin
    DlUrl := Loc; DlHeaders := ''; Result := True;
  end else if (St = 200) or (St = 206) then begin
    DlUrl := Api; DlHeaders := ApiHeaders('application/octet-stream'); Result := True;
  end else if St = 401 then
    Msg := 'GitHub didn''t accept the token (HTTP 401).'
  else
    Msg := 'GitHub answered HTTP ' + IntToStr(St) + ' for ' + Slices[I].Name + '.';
end;

// ---------------------------------------------------------------- slices --

function HashOk(const F: String; I: Integer): Boolean;
var H: String;
begin
  Result := False;
  if FileSize64(F) <> Slices[I].Size then exit;
  UiTick('Checking Lillith''s data files...', ExtractFileName(F), 0, 0);
  try
    H := Lowercase(GetSHA256OfFile(F));
  except
    Log('Could not read ' + F + ': ' + GetExceptionMessage);
    exit;
  end;
  Result := H = Slices[I].Hash;
  if not Result then Log('REJECTED ' + F + ': SHA-256 mismatch (' + H + ')');
end;

// Put a verified slice at its target name (hard link, else copy).
function PlaceSlice(const Src: String; I: Integer): Boolean;
var T: String;
begin
  T := SliceTarget(I);
  if FileExists(T) then DeleteFile(T);
  Result := CreateHardLink(T, Src, 0);
  if Result then Log('Linked ' + Src + ' -> ' + T)
  else begin
    UiTick('Copying ' + ExtractFileName(Src) + ' next to the setup...', Src, 0, 0);
    Result := FileCopy(Src, T, False);
    if Result then Log('Copied ' + Src + ' -> ' + T)
    else Log('Could not place ' + Src + ' at ' + T);
  end;
end;

// Quick (size-only) count of slices that will need a download.
function MissingSlicesQuick(): Integer;
var I: Integer; T, N: String;
begin
  Result := 0;
  for I := 0 to GetArrayLength(Slices) - 1 do begin
    N := Slices[I].Name;
    T := SliceTarget(I);
    if (FileSize64(T) <> Slices[I].Size)
       and (FileSize64(AddBackslash(SliceDir) + N) <> Slices[I].Size)
       and (FileSize64(AddBackslash(DownloadsDir()) + N) <> Slices[I].Size)
       and (FileSize64(AddBackslash(DownloadsDir()) + SlicePrefix + '-' + IntToStr(I + 1) + '.bin') <> Slices[I].Size)
       and (FileSize64(AddBackslash(DefaultDownloadsDir()) + N) <> Slices[I].Size) then
      Result := Result + 1;
  end;
end;

function FindLocalSlice(I: Integer): Boolean;
var C: array[0..5] of String; K, J: Integer; Dup: Boolean;
begin
  Result := False;
  C[0] := SliceTarget(I);
  C[1] := AddBackslash(SliceDir) + Slices[I].Name;
  C[2] := AddBackslash(DownloadsDir()) + Slices[I].Name;
  C[3] := AddBackslash(DownloadsDir()) + SlicePrefix + '-' + IntToStr(I + 1) + '.bin';
  C[4] := AddBackslash(DefaultDownloadsDir()) + Slices[I].Name;
  C[5] := AddBackslash(DefaultDownloadsDir()) + SlicePrefix + '-' + IntToStr(I + 1) + '.bin';
  for K := 0 to 5 do begin
    Dup := False;
    for J := 0 to K - 1 do if SameText2(C[J], C[K]) then Dup := True;
    if (not Dup) and FileExists(C[K]) then begin
      if HashOk(C[K], I) then begin
        Log(Format('Slice %d found: %s', [I + 1, C[K]]));
        if K = 0 then Result := True else Result := PlaceSlice(C[K], I);
        if Result then exit;
      end;
    end;
  end;
end;

function DownloadSlice(I: Integer; var Msg: String): Boolean;
var Part, Url, Hdr, Loc, Body, Err, Lbl: String; Attempt, St: Integer; Have: Int64; Fresh: Boolean;
begin
  Result := False;
  Part := SliceTarget(I) + '.part';
  Lbl := Format('Downloading part %d of %d from GitHub...', [I + 1, GetArrayLength(Slices)]);
  Fresh := True;
  for Attempt := 1 to DL_ATTEMPTS do begin
    if DlStop then begin Msg := 'The download was stopped.'; exit; end;
    Have := FileSize64(Part);
    if Have > Slices[I].Size then begin DeleteFile(Part); Have := 0; end;
    if Have < Slices[I].Size then begin
      if Fresh or (Attempt > 1) then
        if not ResolveSlice(I, Url, Hdr, Msg) then begin
          Log('Resolve failed: ' + Msg);
          if Pos('401', Msg) > 0 then exit;
          Sleep(2000 * Attempt);
          continue;
        end;
      Fresh := False;
      if Have > 0 then Log('Resuming ' + Slices[I].Name + ' at ' + IntToStr(Have) + ' bytes')
      else Log('Downloading ' + Slices[I].Name);
      if Have > 0 then Hdr := Hdr + 'Range: bytes=' + IntToStr(Have) + '-' + #13#10;
      if not HttpGet(Url, Hdr, False, Part, Have, Slices[I].Size, Lbl, St, Loc, Body, Err) then begin
        Log(Format('Attempt %d failed: %s', [Attempt, Err]));
        Msg := 'Download failed: ' + Err;
        if DlStop then begin Msg := 'The download was stopped.'; exit; end;
        Sleep(2000 * Attempt);
        continue;
      end;
      Log(Format('Attempt %d: HTTP %d', [Attempt, St]));
      if St = 416 then DeleteFile(Part)
      else if (St <> 200) and (St <> 206) then begin
        Msg := 'GitHub answered HTTP ' + IntToStr(St) + ' while downloading ' + Slices[I].Name + '.';
        Log(Msg);
        Sleep(2000 * Attempt);
        continue;
      end;
    end;
    if FileSize64(Part) = Slices[I].Size then begin
      if HashOk(Part, I) then begin
        if FileExists(SliceTarget(I)) then DeleteFile(SliceTarget(I));
        Result := RenameFile(Part, SliceTarget(I));
        if not Result then Msg := 'Couldn''t rename ' + Part
        else Log(Format('Slice %d downloaded and verified', [I + 1]));
        exit;
      end;
      Log('Downloaded ' + Slices[I].Name + ' has the wrong checksum; starting it again.');
      DeleteFile(Part);
      Msg := 'The downloaded ' + Slices[I].Name + ' was damaged (checksum mismatch).';
    end;
  end;
end;

procedure DlStopClick(Sender: TObject);
begin
  if MsgBox('Stop downloading? What has arrived so far is kept, and the next run carries on from there.', mbConfirmation, MB_YESNO) = IDYES then
    DlStop := True;
end;

function FindGhExe(): String;
begin
  Result := FileSearch('gh.exe', GetEnv('PATH'));
  if Result = '' then begin
    Result := ExpandConstant('{commonpf64}\GitHub CLI\gh.exe');
    if not FileExists(Result) then Result := ExpandConstant('{localappdata}\Programs\GitHub CLI\gh.exe');
    if not FileExists(Result) then Result := '';
  end;
end;

// Token from env or gh. Never logged.
function AutoToken(var Source: String): String;
var Gh: String; RC: Integer; ExecOut: TExecOutput;
begin
  Result := Trim(GetEnv('GH_TOKEN')); Source := 'GH_TOKEN';
  if Result = '' then begin Result := Trim(GetEnv('GITHUB_TOKEN')); Source := 'GITHUB_TOKEN'; end;
  if Result <> '' then exit;
  Gh := FindGhExe();
  if Gh <> '' then begin
    try
      if ExecAndCaptureOutput(Gh, 'auth token --hostname github.com', '', SW_HIDE, ewWaitUntilTerminated, RC, ExecOut) and (RC = 0)
         and (GetArrayLength(ExecOut.StdOut) > 0) then begin
        Result := Trim(ExecOut.StdOut[0]); Source := 'gh auth token';
      end;
    except
      Result := '';
    end;
  end;
  if Result = '' then Source := '';
end;

// Called once before the first page: decide whether the token page is needed.
procedure DecideTokenPage();
var Src, M: String;
begin
  if TokenChecked then exit;
  TokenChecked := True;
  TokenPageNeeded := False;
  if MissingSlicesQuick() = 0 then begin Log('All data files are already here.'); exit; end;
  GhToken := AutoToken(Src);
  if GhToken <> '' then begin
    Log('GitHub token taken from ' + Src + '.');
    M := LoadRelease();
    if M = '' then exit;
    Log('That token didn''t work: ' + M);
    GhToken := '';
  end;
  TokenPageNeeded := True;
end;

function TokenPageShouldSkip(): Boolean;
begin
  DecideTokenPage();
  if WizardSilent then begin Result := True; exit; end;
  Result := not TokenPageNeeded;
end;

function TokenPageNext(): Boolean;
var M: String;
begin
  Result := True;
  GhToken := Trim(TokenPage.Values[0]);
  AssetsJson := '';
  if GhToken = '' then begin
    MsgBox('Paste a GitHub token, or put the three Lillith-Setup-N.bin files next to Lillith-Setup.exe (or in Downloads) and run it again.', mbError, MB_OK);
    Result := False; exit;
  end;
  WizardForm.NextButton.Enabled := False;
  try
    M := LoadRelease();
  finally
    WizardForm.NextButton.Enabled := True;
  end;
  if M <> '' then begin
    MsgBox(M, mbError, MB_OK);
    GhToken := '';
    Result := False;
  end;
end;

procedure CreateTokenPage(AfterID: Integer);
begin
  TokenPage := CreateInputQueryPage(AfterID,
    'Download Lillith''s data',
    'Setup needs to fetch about 2.3 GB of Lillith''s files from GitHub.',
    'Her GitHub repository is private, so setup needs a GitHub token that can read it. ' +
    'It''s only used for this download and isn''t saved anywhere.' + #13#10 + #13#10 +
    'To make one: github.com > Settings > Developer settings > Personal access tokens > Fine-grained tokens > ' +
    'Generate new token. Repository access: Only select repositories > Lillith-Desktop-Avatar. ' +
    'Permissions: Contents > Read-only. Copy the token (github_pat_...) and paste it here.' + #13#10 + #13#10 +
    'Already have Lillith-Setup-1/2/3.bin? Cancel, put them next to this setup or in Downloads, and run it again.');
  TokenPage.Add('GitHub token:', True);
end;

// The whole job: every slice verified at its target, downloading as needed.
function EnsureSlices(var Msg: String): Boolean;
var I, Missing: Integer; Src: String;
begin
  Result := False; Msg := ''; DlStop := False;
  DlPage := CreateOutputProgressPage('Getting Lillith''s data files', 'Checking, and downloading anything that''s missing.');
  DlStopButton := TNewButton.Create(DlPage);
  DlStopButton.Caption := 'Stop';
  DlStopButton.Parent := DlPage.Surface;
  DlStopButton.Top := DlPage.ProgressBar.Top + DlPage.ProgressBar.Height + ScaleY(8);
  DlStopButton.Width := ScaleX(80);
  DlStopButton.Height := WizardForm.CancelButton.Height;
  DlStopButton.OnClick := @DlStopClick;
  DlPage.Show;
  try
    Missing := 0;
    for I := 0 to GetArrayLength(Slices) - 1 do begin
      Slices[I].Ok := FindLocalSlice(I);
      if not Slices[I].Ok then Missing := Missing + 1;
    end;
    if Missing = 0 then begin Result := True; exit; end;
    if not DirWritable(SliceDir) then begin
      Msg := 'Setup can''t save files in ' + SliceDir + '. Move Lillith-Setup.exe to your Downloads folder and run it from there.';
      exit;
    end;
    if GhToken = '' then GhToken := AutoToken(Src);
    if GhToken = '' then begin
      Msg := Format('%d of Lillith''s data files are missing or damaged, and setup has no GitHub token to download them.', [Missing]) + #13#10 +
        'Set GH_TOKEN, sign in with the GitHub CLI (gh auth login), or run setup again and paste a token when asked.';
      exit;
    end;
    for I := 0 to GetArrayLength(Slices) - 1 do
      if not Slices[I].Ok then begin
        if not DownloadSlice(I, Msg) then exit;
        Slices[I].Ok := True;
      end;
    Result := True;
  finally
    DlPage.Hide;
  end;
end;

procedure InitSliceLookup();
begin
  InitSlices();
  SliceDir := ExpandConstant('{src}');
  SlicePrefix := ChangeFileExt(ExtractFileName(ExpandConstant('{srcexe}')), '');
end;
