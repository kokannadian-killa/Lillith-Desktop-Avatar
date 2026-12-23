// shared SVG motif helpers
function drips(w, seed, color1='#ff1744', color2='#5a0010', maxLen=18){
  let r=seed; const rnd=()=>{r=(r*9301+49297)%233280;return r/233280};
  let d=`M0 0 H${w} V3 `; let x=w;
  const pts=[]; let cx=6;
  while(cx<w-10){ pts.push(cx); cx+=14+rnd()*34; }
  pts.reverse();
  for(const px of pts){
    const len=4+rnd()*maxLen, wd=3+rnd()*3;
    d+=`L${px+wd+3} 3 Q${px+wd} 4 ${px+wd} ${len*0.6} Q${px+wd} ${len+2} ${px} ${len+2} Q${px-wd} ${len+2} ${px-wd} ${len*0.6} Q${px-wd} 4 ${px-wd-3} 3 `;
  }
  d+=`L0 3 Z`;
  const id='g'+seed;
  return `<svg width="${w}" height="${maxLen+8}" viewBox="0 0 ${w} ${maxLen+8}" style="display:block;overflow:visible">
   <defs><linearGradient id="${id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${color1}"/><stop offset="1" stop-color="${color2}"/></linearGradient></defs>
   <path d="${d}" fill="url(#${id})" style="filter:drop-shadow(0 0 4px rgba(255,23,68,.7))"/>
   <path d="M0 0.5 H${w}" stroke="#ff8aa0" stroke-opacity=".7" stroke-width="1"/></svg>`;
}
function knifeDivider(w, color='#ff2bd6'){
  const h=14, y=7, guard=34, tip=w-8;
  return `<svg width="${w}" height="${h+10}" viewBox="0 0 ${w} ${h+10}" style="display:block;overflow:visible">
   <g style="filter:drop-shadow(0 0 3px ${color}) drop-shadow(0 0 8px ${color}88)">
    <rect x="8" y="${y-2}" width="${guard-12}" height="4" rx="2" fill="#2a0a26" stroke="${color}" stroke-width="1"/>
    <circle cx="14" cy="${y}" r="1" fill="${color}"/><circle cx="22" cy="${y}" r="1" fill="${color}"/>
    <rect x="${guard-4}" y="${y-5}" width="3" height="10" rx="1" fill="${color}"/>
    <path d="M${guard} ${y-2.5} L${tip-30} ${y-2.5} Q${tip-8} ${y-2} ${tip} ${y} L${guard} ${y+1.6} Z" fill="#1a0616" stroke="${color}" stroke-width="1"/>
    <path d="M${guard+2} ${y-1.4} L${tip-26} ${y-1.4}" stroke="#fff" stroke-opacity=".55" stroke-width=".6"/>
   </g>
   <path d="M${tip-14} ${y+1.4} q1.6 3 0 5 q-1.6 -2 0 -5Z" fill="#ff1744" style="filter:drop-shadow(0 0 3px #ff1744)"/>
   <circle cx="${tip-14}" cy="${y+12}" r="1.4" fill="#ff1744" style="filter:drop-shadow(0 0 3px #ff1744)"/>
  </svg>`;
}
function horns(size=22,color='#ff2bd6'){
  return `<svg width="${size*1.6}" height="${size}" viewBox="0 0 32 20" style="overflow:visible;filter:drop-shadow(0 0 3px ${color}) drop-shadow(0 0 7px ${color}aa)">
   <path d="M9 19 C6 13 3 8 1 1 C6 6 11 10 13 17 Z" fill="none" stroke="${color}" stroke-width="1.4" stroke-linejoin="round"/>
   <path d="M23 19 C26 13 29 8 31 1 C26 6 21 10 19 17 Z" fill="none" stroke="${color}" stroke-width="1.4" stroke-linejoin="round"/></svg>`;
}
function spade(size=12,color='#ff2bd6'){
  return `<svg width="${size}" height="${size*1.2}" viewBox="0 0 10 12" style="overflow:visible;filter:drop-shadow(0 0 3px ${color})">
   <path d="M5 0 C7 3 10 4.5 10 7 C10 9 8 9.6 6.2 8.6 L7 12 H3 L3.8 8.6 C2 9.6 0 9 0 7 C0 4.5 3 3 5 0Z" fill="${color}"/></svg>`;
}
function tail(w=120,color='#ff2bd6'){
  return `<svg width="${w}" height="22" viewBox="0 0 ${w} 22" style="overflow:visible;filter:drop-shadow(0 0 3px ${color})">
   <path d="M0 16 C${w*0.3} 22 ${w*0.5} 2 ${w-14} 11" fill="none" stroke="${color}" stroke-width="1.3"/>
   <path d="M${w-14} 11 l4 -6 c2 3 6 4 8 6 c-2 2 -6 3 -8 6 z" fill="${color}"/></svg>`;
}
document.querySelectorAll('[data-drips]').forEach(e=>{e.innerHTML=drips(+e.dataset.w||e.offsetWidth,+e.dataset.drips,undefined,undefined,+(e.dataset.len||18))});
document.querySelectorAll('[data-knife]').forEach(e=>{e.innerHTML=knifeDivider(+e.dataset.w||e.offsetWidth,e.dataset.knife||'#ff2bd6')});
document.querySelectorAll('[data-horns]').forEach(e=>{e.innerHTML=horns(+e.dataset.horns||22,e.dataset.c||'#ff2bd6')});
document.querySelectorAll('[data-spade]').forEach(e=>{e.innerHTML=spade(+e.dataset.spade||12,e.dataset.c||'#ff2bd6')});
document.querySelectorAll('[data-tail]').forEach(e=>{e.innerHTML=tail(+e.dataset.tail||120,e.dataset.c||'#ff2bd6')});
