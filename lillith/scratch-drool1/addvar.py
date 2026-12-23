# addvar.py clip: add clip -> 'idle' in make_manifest_v2.py VARIANT_OF (idle rotation list)
import sys,re
p='/workspace/lillith/wt-drool1/tools/video-pipeline/make_manifest_v2.py'; s=open(p).read(); c=sys.argv[1]
if f"'{c}': 'idle'" in s: sys.exit()
mk="# idle-tease batch 1 (art/drool-strand-1): idle/waiting rotation variants\n"
if mk not in s:
    i=s.index("VARIANT_OF.update({'stalk_prowl_right'"); s=s[:i]+mk+"VARIANT_OF.update({})\n"+s[i:]
s=s.replace(mk+"VARIANT_OF.update({", mk+"VARIANT_OF.update({"+f"'{c}': 'idle', ",1)
open(p,'w').write(s)
