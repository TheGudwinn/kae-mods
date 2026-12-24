// KV3 v5 (binary) reader/writer that keeps node types, so an unchanged file comes back byte for byte
const {lz4}=require('./hud.cjs');
const al=(p,a)=>(p+a-1)&~(a-1);
function dec(d){const H=[];for(let p=20;p<120;p+=4)H.push(d.readInt32LE(p));
const [method,,b1,b4,b8,types,,, ,blocks,blobs,b2,bcs,u1,c1,u2,c2,B1,B2,B4,B8,x1,objs,arrs,x2]=H;if(blocks||blobs)throw 'blobs';
let p=120;const A=method?lz4(d.subarray(p,p+c1),u1):d.subarray(p,p+u1);p+=method?c1:u1;const B=method?lz4(d.subarray(p,p+c2),u2):d.subarray(p,p+u2);p+=method?c2:u2;
const seg=(b,s,n1,n2,n4,n8)=>{const o={b,1:s};o[2]=al(s+n1,2);o[4]=al(o[2]+n2*2,4);let e=o[4]+n4*4;if(n8)e=al(e,8);o[8]=e;o.end=e+n8*8;return o};
const s1=seg(A,0,b1,b2,b4,b8),s2=seg(B,objs*4,B1,B2,B4,B8);let ol=0,tp=s2.end;const tEnd=tp+types;
const g=(s,n)=>{const v=n===8?s.b.subarray(s[8],s[8]+8).toString('hex'):n===4?s.b.readInt32LE(s[4]):n===2?s.b.readUInt16LE(s[2]):s.b[s[1]];s[n]+=n;return v};
const nstr=g(s1,4),str=[];for(let i=0;i<nstr;i++){const e=A.indexOf(0,s1[1]);str.push(A.toString('utf8',s1[1],e));s1[1]=e+1}
let cur=s2,oth=s1;const ty=()=>{const t=B[tp++];return t&0x80?[t&0x3f,B[tp++],t]:[t]};const id=()=>{const i=g(cur,4);return i<0?null:str[i]};
const size={2:1,3:8,4:8,5:8,11:4,12:4,19:4,20:2,21:2,22:1,23:1};
const val=t=>{const k=t[0];if(size[k])return{t,v:g(cur,size[k])};if(k===6)return{t,v:id()};
if(k===8){const n=g(cur,4),v=[];for(let i=0;i<n;i++)v.push(val(ty()));return{t,v}}
if(k===10||k===24){const n=k===24?g(cur,1):g(cur,4),it=ty(),v=[];for(let i=0;i<n;i++)v.push(val(it));return{t,it,v}}
if(k===25){const n=g(cur,1),it=ty();[cur,oth]=[oth,cur];const v=[];for(let i=0;i<n;i++)v.push(val(it));[cur,oth]=[oth,cur];return{t,it,v}}
if(k===9){const n=B.readInt32LE(ol*4);ol++;const v=[];for(let i=0;i<n;i++){const kt=ty();const key=id();v.push([key,val(kt)])}return{t,v}}
if([1,13,14,15,16,17,18,26,27].includes(k))return{t};throw 'type '+k};
const root=val(ty());if(tp!==tEnd)throw 'types left '+(tEnd-tp);
return{root,str,tail:Buffer.from(B.subarray(tEnd)),A,B,H,guid:Buffer.from(d.subarray(4,20))}}
function enc(doc){const S=()=>({1:[],2:[],4:[],8:[]}),s1=S(),s2=S(),ol=[],ty=[];let cur=s2,oth=s1,aux=0,arrs=0,objn=0;const str=[],ix=new Map;const sid=x=>{if(x===null)return-1;if(!ix.has(x)){ix.set(x,str.length);str.push(x)}return ix.get(x)};
const pt=t=>{ty.push(t.length>1?t[2]:t[0]);if(t.length>1)ty.push(t[1])};const size={2:1,3:8,4:8,5:8,11:4,12:4,19:4,20:2,21:2,22:1,23:1};
const w=o=>{const k=o.t[0];if(size[k])return cur[size[k]].push(o.v);if(k===6)return cur[4].push(sid(o.v));
if(k===8){arrs++;cur[4].push(o.v.length);for(const x of o.v){pt(x.t);w(x)}return}
if(k===10||k===24){arrs++;cur[k===24?1:4].push(o.v.length);pt(o.it);o.v.forEach(w);return}
if(k===25){aux++;cur[1].push(o.v.length);pt(o.it);[cur,oth]=[oth,cur];o.v.forEach(w);[cur,oth]=[oth,cur];return}
if(k===9){objn++;ol.push(o.v.length);for(const[key,x]of o.v){pt(x.t);cur[4].push(sid(key));w(x)}}};
pt(doc.root.t);w(doc.root);
const pack=(start,s,pre)=>{const n1=pre.length+s[1].length;let p=start+n1;const o2=al(p,2),o4=al(o2+s[2].length*2,4);let e=o4+s[4].length*4;const o8=s[8].length?al(e,8):e;e=o8+s[8].length*8;const b=Buffer.alloc(e);pre.copy(b,start);s[1].forEach((v,i)=>b[start+pre.length+i]=v);s[2].forEach((v,i)=>b.writeUInt16LE(v,o2+i*2));s[4].forEach((v,i)=>b.writeInt32LE(v,o4+i*4));s[8].forEach((v,i)=>Buffer.from(v,'hex').copy(b,o8+i*8));return b};
s1[4].unshift(str.length);const A=pack(0,s1,Buffer.concat(str.map(x=>Buffer.from(x+'\0'))));
const b0=pack(ol.length*4,s2,Buffer.alloc(0));ol.forEach((v,i)=>b0.writeInt32LE(v,i*4));const B=Buffer.concat([b0,Buffer.from(ty),doc.tail]);
const lit=s=>{const h=[];if(s.length<15)h.push(s.length<<4);else{h.push(0xf0);let r=s.length-15;while(r>=255){h.push(255);r-=255}h.push(r)}return Buffer.concat([Buffer.from(h),s])};
const ca=lit(A),cb=lit(B),H=[...doc.H];const n1=Buffer.concat(str.map(x=>Buffer.from(x+'\0'))).length+s1[1].length;
H[0]=1;H[2]=n1;H[3]=s1[4].length;H[4]=s1[8].length;H[5]=ty.length;H[7]=A.length+B.length;H[8]=ca.length+cb.length;H[11]=s1[2].length;H[13]=A.length;H[14]=ca.length;H[15]=B.length;H[16]=cb.length;H[17]=s2[1].length;H[18]=s2[2].length;H[19]=s2[4].length;H[20]=s2[8].length;H[22]=ol.length;H[23]=arrs;H[6]=((aux+arrs)<<16)|objn;
const h=Buffer.alloc(120);Buffer.from([5,0x33,0x56,0x4b]).copy(h);doc.guid.copy(h,4);H.forEach((v,i)=>h.writeInt32LE(v,20+i*4));return{buf:Buffer.concat([h,ca,cb]),A,B,H}}
module.exports={dec,enc};
if(require.main===module){const {ls,read}=require('./vpkls.cjs'),{blocks,G,A}=require('./dump.cjs');const all=ls(G+'pak01_dir.vpk').filter(e=>/^panorama\/layout\/.*vxml_c$/.test(e.n));let ok=0,bad={},hd=new Set;
for(const e of all){try{const L=blocks(read(G+'pak01_dir.vpk',e)).LaCo;const d=dec(L),r=enc(d);const same=Buffer.compare(r.A,d.A)===0&&Buffer.compare(r.B,d.B)===0;r.H.forEach((v,i)=>{if(v!==d.H[i]&&![0,8,14,16].includes(i))hd.add(i+':'+d.H[i]+'>'+v)});if(same)ok++;else bad[e.n]=[r.A.equals(d.A),r.B.equals(d.B)]}catch(x){bad[e.n]=String(x.message||x)}}
console.log('files',all.length,'identical',ok,'bad',Object.entries(bad).slice(0,6),'header diffs',[...hd].slice(0,12));
const show=(o,k='',n=0)=>{const p=' '.repeat(n)+k;if(o.t[0]===9){console.log(p+'{} '+o.t);o.v.forEach(([k,x])=>show(x,k+': ',n+1))}else if(Array.isArray(o.v)&&typeof o.v[0]==='object'&&o.v[0]&&o.v[0].t[0]>=6&&o.v[0].t[0]<=10){console.log(p+'[] '+o.t+' it='+o.it);o.v.forEach(x=>show(x,'- ',n+1))}else console.log(p+JSON.stringify(Array.isArray(o.v)?o.v.map(x=>x.v):o.v)+' '+o.t+(o.it?' it='+o.it:''))};
show(dec(blocks(read(A+'pak46_dir.vpk',ls(A+'pak46_dir.vpk').find(e=>/data_feed/.test(e.n)))).LaCo).root)}
