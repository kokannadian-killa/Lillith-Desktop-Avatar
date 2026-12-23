let __r=7; const rnd=()=>{__r=(__r*9301+49297)%233280;return __r/233280};
function seed(s){__r=s}
// heavy irregular top-edge drips
function drips(w, s, maxLen=40){
  seed(s); let d=`M0 0 H${w} V5 `; const pts=[]; let cx=w-4;
  while(cx>6){ pts.push(cx); cx-=8+rnd()*30; }
  for(const px of pts){
    const big=rnd()<0.35, len=(big?0.55+rnd()*0.45:0.12+rnd()*0.35)*maxLen, wd=big?3+rnd()*3:1.6+rnd()*2.4, b=wd*(1.15+rnd()*0.4);
    d+=`L${px+wd+4} 5 Q${px+wd} 6 ${px+wd*0.8} ${len*0.5} L${px+wd*0.7} ${len-b} Q${px+b} ${len-b*0.3} ${px+b*0.9} ${len} Q${px+b*0.6} ${len+b*1.2} ${px} ${len+b*1.1} Q${px-b*0.6} ${len+b*1.2} ${px-b*0.9} ${len} Q${px-b} ${len-b*0.3} ${px-wd*0.7} ${len-b} L${px-wd*0.8} ${len*0.5} Q${px-wd} 6 ${px-wd-4} 5 `;
  }
  d+=`L0 5 Z`;
  const id='g'+s+'_'+Math.floor(rnd()*1e6);
  return `<svg width="${w}" height="${maxLen+14}" viewBox="0 0 ${w} ${maxLen+14}" style="display:block;overflow:visible">
   <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4a0008"/><stop offset=".25" stop-color="#9a0014"/><stop offset=".85" stop-color="#d0001c"/><stop offset="1" stop-color="#ff2a3c"/></linearGradient></defs>
   <path d="${d}" fill="url(#${id})" style="filter:drop-shadow(0 0 3px rgba(255,26,46,.6)) drop-shadow(0 2px 2px rgba(0,0,0,.8))"/>
   <path d="M0 1 H${w}" stroke="#ff5a6a" stroke-opacity=".55" stroke-width="1"/></svg>`;
}
// vertical runs down an edge (h tall)
function edgeRuns(h, s, n=3){
  seed(s); let out='';
  for(let i=0;i<n;i++){
    const x=3+rnd()*6, len=h*(0.15+rnd()*0.55), w=1.6+rnd()*2.2, y0=rnd()*h*0.15;
    out+=`<path d="M${x-w} ${y0} Q${x-w*0.6} ${y0+len*0.5} ${x-w*0.5} ${y0+len-4} Q${x-w*1.6} ${y0+len+3} ${x} ${y0+len+5} Q${x+w*1.6} ${y0+len+3} ${x+w*0.5} ${y0+len-4} Q${x+w*0.6} ${y0+len*0.5} ${x+w} ${y0} Z" fill="url(#vr${s})"/>`;
  }
  return `<svg width="14" height="${h}" viewBox="0 0 14 ${h}" style="display:block;overflow:visible;filter:drop-shadow(0 0 3px rgba(255,26,46,.5))"><defs><linearGradient id="vr${s}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5a000a"/><stop offset="1" stop-color="#d0001c"/></linearGradient></defs>${out}</svg>`;
}
// splatter specks
function splat(w,h,s,n=14){
  seed(s); let o='';
  const cx=w*0.5, cy=h*0.5;
  o+=`<circle cx="${cx}" cy="${cy}" r="${2.5+rnd()*2}" fill="#a00016"/>`;
  for(let i=0;i<n;i++){const a=rnd()*6.28, r=4+rnd()*Math.min(w,h)*0.45, sz=0.5+rnd()*1.8;
    const x=cx+Math.cos(a)*r, y=cy+Math.sin(a)*r*0.7;
    o+=`<ellipse cx="${x}" cy="${y}" rx="${sz*(1+rnd())}" ry="${sz}" transform="rotate(${a*57} ${x} ${y})" fill="${rnd()<.5?'#c4001a':'#7a000e'}"/>`;}
  return `<svg width="${w}" height="${h}" style="overflow:visible;filter:drop-shadow(0 0 2px rgba(255,26,46,.5))">${o}</svg>`;
}
// pool under a button
function pool(w,h){
  return `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" style="overflow:visible;filter:drop-shadow(0 0 6px rgba(255,26,46,.45))">
  <defs><radialGradient id="pl" cx=".5" cy=".4" r=".6"><stop offset="0" stop-color="#d0001c"/><stop offset=".7" stop-color="#7a000e"/><stop offset="1" stop-color="#3a0006"/></radialGradient></defs>
  <path d="M${w*0.06} ${h*0.5} C${w*0.04} ${h*0.1} ${w*0.3} ${h*0.05} ${w*0.5} ${h*0.12} C${w*0.7} 0 ${w*0.98} ${h*0.1} ${w*0.95} ${h*0.5} C${w*0.99} ${h*0.85} ${w*0.75} ${h} ${w*0.55} ${h*0.9} C${w*0.4} ${h*1.02} ${w*0.12} ${h*0.95} ${w*0.06} ${h*0.5}Z" fill="url(#pl)"/>
  <ellipse cx="${w*0.4}" cy="${h*0.35}" rx="${w*0.16}" ry="${h*0.1}" fill="#ff6b78" opacity=".35"/>
  <circle cx="${w*1.03}" cy="${h*0.7}" r="2.2" fill="#9a0014"/><circle cx="${w*-0.02}" cy="${h*0.4}" r="1.6" fill="#9a0014"/></svg>`;
}
// serrated, bloodied dagger divider
function knifeDivider(w, color='#ff1a2e'){
  const y=8, guard=36, tip=w-6, bl=tip-guard;
  let serr=`M${guard} ${y-3}`; for(let x=guard+4;x<guard+bl*0.55;x+=5){serr+=` L${x} ${y-5.2} L${x+2.5} ${y-3}`}
  serr+=` L${tip-28} ${y-3} Q${tip-8} ${y-2} ${tip} ${y} L${guard} ${y+2} Z`;
  seed(w+color.length*13);
  let smear=''; for(let i=0;i<4;i++){const x=guard+bl*(0.35+rnd()*0.5); smear+=`<ellipse cx="${x}" cy="${y-0.3}" rx="${6+rnd()*14}" ry="${1.1+rnd()*0.8}" fill="#8a0010" opacity=".9"/>`}
  return `<svg width="${w}" height="34" viewBox="0 0 ${w} 34" style="display:block;overflow:visible">
   <defs><linearGradient id="st${w}${color.slice(1)}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#d8c8cc"/><stop offset=".45" stop-color="#5a4a50"/><stop offset="1" stop-color="#1a1014"/></linearGradient></defs>
   <g style="filter:drop-shadow(0 0 3px ${color}) drop-shadow(0 0 7px ${color}88)">
    <rect x="4" y="${y-2.5}" width="${guard-10}" height="5" rx="2" fill="#1a0306" stroke="${color}" stroke-width="1"/>
    <path d="M8 ${y-2.5} l3 5 M13 ${y-2.5} l3 5 M18 ${y-2.5} l3 5 M23 ${y-2.5} l3 5" stroke="${color}" stroke-opacity=".6" stroke-width=".7"/>
    <rect x="${guard-5}" y="${y-6}" width="3.5" height="12" rx="1" fill="${color}"/>
    <path d="${serr}" fill="url(#st${w}${color.slice(1)})" stroke="${color}" stroke-width=".9"/>
   </g>
   ${smear}
   <path d="M${tip-40} ${y+1.6} Q${tip-20} ${y+1} ${tip-2} ${y+0.2} L${tip-6} ${y+2} Z" fill="#c4001a"/>
   <path d="M${tip-18} ${y+1.4} q2.2 4 0 7 q-2.2 -3 0 -7Z" fill="#d0001c" style="filter:drop-shadow(0 0 3px #ff1a2e)"/>
   <path d="M${tip-18} ${y+13} q1.6 3 0 5 q-1.6 -2 0 -5Z" fill="#d0001c"/>
   <circle cx="${tip-18}" cy="${y+23}" r="1.3" fill="#c4001a"/>
   <g transform="translate(${guard+bl*0.3},${y+6})">${[0,1,2,3,4].map(i=>`<circle cx="${(i*11)%23-6}" cy="${(i*7)%9}" r="${0.6+(i%3)*0.4}" fill="#9a0014"/>`).join('')}</g>
  </svg>`;
}
function horns(size=22,color='#ff2bd6'){
  return `<svg width="${size*1.6}" height="${size}" viewBox="0 0 32 20" style="overflow:visible;filter:drop-shadow(0 0 3px ${color}) drop-shadow(0 0 7px ${color}aa)">
   <path d="M9 19 C6 13 3 8 1 1 C6 6 11 10 13 17 Z" fill="none" stroke="${color}" stroke-width="1.4" stroke-linejoin="round"/>
   <path d="M23 19 C26 13 29 8 31 1 C26 6 21 10 19 17 Z" fill="none" stroke="${color}" stroke-width="1.4" stroke-linejoin="round"/></svg>`;
}
function spade(size=12,color='#ff1a2e'){
  return `<svg width="${size}" height="${size*1.2}" viewBox="0 0 10 12" style="overflow:visible;filter:drop-shadow(0 0 3px ${color})">
   <path d="M5 0 C7 3 10 4.5 10 7 C10 9 8 9.6 6.2 8.6 L7 12 H3 L3.8 8.6 C2 9.6 0 9 0 7 C0 4.5 3 3 5 0Z" fill="${color}"/></svg>`;
}
function tail(w=120,color='#ff2bd6'){
  return `<svg width="${w}" height="22" viewBox="0 0 ${w} 22" style="overflow:visible;filter:drop-shadow(0 0 3px ${color})">
   <path d="M0 16 C${w*0.3} 22 ${w*0.5} 2 ${w-14} 11" fill="none" stroke="${color}" stroke-width="1.3"/>
   <path d="M${w-14} 11 l4 -6 c2 3 6 4 8 6 c-2 2 -6 3 -8 6 z" fill="${color}"/></svg>`;
}
// grime + scratches overlay
function grime(w,h){
  seed(99); let sc='';
  for(let i=0;i<46;i++){const x=rnd()*w,y=rnd()*h,l=10+rnd()*90,a=-30+rnd()*60;
    sc+=`<line x1="${x}" y1="${y}" x2="${x+Math.cos(a/57)*l}" y2="${y+Math.sin(a/57)*l}" stroke="#ffd0d4" stroke-opacity="${0.04+rnd()*0.07}" stroke-width="${0.4+rnd()*0.5}"/>`}
  return `<svg width="${w}" height="${h}"><filter id="nz"><feTurbulence type="fractalNoise" baseFrequency=".9" numOctaves="3" seed="4"/><feColorMatrix values="0 0 0 0 .55  0 0 0 0 .1  0 0 0 0 .12  0 0 0 .45 -.2"/></filter>
  <filter id="nz2"><feTurbulence type="fractalNoise" baseFrequency=".012" numOctaves="3" seed="9"/><feColorMatrix values="0 0 0 0 .35  0 0 0 0 0  0 0 0 0 .02  0 0 0 .5 -.3"/></filter>
  <rect width="100%" height="100%" filter="url(#nz)"/><rect width="100%" height="100%" filter="url(#nz2)"/>${sc}</svg>`;
}
const q=(sel,f)=>document.querySelectorAll(sel).forEach(f);
q('[data-drips]',e=>{e.innerHTML=drips(+e.dataset.w||e.offsetWidth,+e.dataset.drips,+(e.dataset.len||40))});
q('[data-knife]',e=>{e.innerHTML=knifeDivider(+e.dataset.w||e.offsetWidth,e.dataset.knife||'#ff1a2e')});
q('[data-horns]',e=>{e.innerHTML=horns(+e.dataset.horns||22,e.dataset.c||'#ff2bd6')});
q('[data-spade]',e=>{e.innerHTML=spade(+e.dataset.spade||12,e.dataset.c||'#ff1a2e')});
q('[data-tail]',e=>{e.innerHTML=tail(+e.dataset.tail||120,e.dataset.c||'#ff2bd6')});
q('[data-runs]',e=>{e.innerHTML=edgeRuns(+e.dataset.h,+e.dataset.runs,+(e.dataset.n||3))});
q('[data-splat]',e=>{e.innerHTML=splat(+e.dataset.w||40,+e.dataset.h||30,+e.dataset.splat,+(e.dataset.n||14))});
q('[data-pool]',e=>{e.innerHTML=pool(+e.dataset.w,+e.dataset.h)});
q('.grime',e=>{e.innerHTML=grime(document.body.offsetWidth,document.body.offsetHeight)});
