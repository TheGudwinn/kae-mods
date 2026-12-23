const {ls,read}=require('./vpkls.cjs'),{blocks,G,A}=require('./dump.cjs');const g=ls(G+'pak01_dir.vpk');
// lz4 block
function lz4(s,n){const o=Buffer.alloc(n);let i=0,p=0;while(i<s.length){const t=s[i++];let l=t>>4;if(l===15){let b;do{b=s[i++];l+=b}while(b===255)}s.copy(o,p,i,i+l);i+=l;p+=l;if(i>=s.length)break;const off=s.readUInt16LE(i);i+=2;let m=t&15;if(m===15){let b;do{b=s[i++];m+=b}while(b===255)}m+=4;for(let k=0;k<m;k++,p++)o[p]=o[p-off]}return o.subarray(0,p)}
module.exports={lz4};
if(require.main===module){
const strs=n=>{const e=g.find(e=>e.n==='panorama/layout/'+n+'.vxml_c');if(!e)return console.log('no '+n);const d=blocks(read(G+'pak01_dir.vpk',e)).LaCo;const h=[];for(let p=20;p<120;p+=4)h.push(d.readInt32LE(p));
const u1=h[13],c1=h[14];const out=lz4(d.subarray(120,120+c1),u1);console.log('==',n,'method',h[0],'u1',u1,'c1',c1,'u2',h[15],'c2',h[16],'len',d.length);console.log(out.toString('latin1').replace(/[^\x20-\x7e]+/g,' | ').slice(0,3800))};
['hud','citadel_hud_top_bar_player','citadel_hud_top_bar'].forEach(strs);
const css=n=>{const e=g.find(e=>e.n==='panorama/styles/'+n+'.vcss_c');const t=blocks(read(G+'pak01_dir.vpk',e)).DATA.toString('latin1');console.log('--css',n,[...new Set([...t.matchAll(/\.([A-Za-z_]*(?:ocal|dead|Dead|alive|kill|Kill|self|Self|respawn|Respawn)[A-Za-z_]*)/g)].map(m=>m[1]))].join(' '))};
['citadel_hud_top_bar_player','citadel_hud_top_bar','hud'].forEach(n=>{try{css(n)}catch(e){console.log(n,'-')}});
const f=A+'pak46_dir.vpk';const js=blocks(read(f,ls(f).find(e=>/netrace\.vjs/.test(e.n)))).DATA.toString('utf8');console.log('--- identifiers in netrace about the own player/top bar');console.log([...new Set([...js.matchAll(/["'`]([A-Za-z_]*(?:ocal|TopBar|topbar|Souls|Hero|hero|Player)[A-Za-z_]*)["'`]/g)].map(m=>m[1]))].join(' '));console.log([...new Set([...js.matchAll(/\.(GetParent|FindChildTraverse|FindChildrenWithClassTraverse|BHasClass|GetDialogVariable\w*|GetAttribute\w*|paneltype|text|heroname|heroid|GetContextPanel|IsValid|Children|Data|AccountID|accountid|steamid)\b/g)].map(m=>m[1]))].join(' '))}
