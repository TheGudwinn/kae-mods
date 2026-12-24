const fs=require('fs'),zlib=require('zlib'),path=require('path');const {ls,read}=require('./vpkls.cjs'),{blocks,G}=require('./dump.cjs'),{dec,enc}=require('./kv5.cjs');
const P=G+'pak01_dir.vpk',all=ls(P),get=n=>read(P,all.find(e=>e.n===n));const SCRIPT='panorama/scripts/kaemods/kae_moments.vjs_c',src=fs.readFileSync(path.join(__dirname,'kae_moments.js'));new Function(src.toString());
const s=v=>({t:[6],v}),line=(a,b)=>({t:[25],it:[11],v:[a,b].map(v=>({t:[11],v}))}),obj=v=>({t:[9],v});const f=(o,k)=>o.v.find(x=>x[0]===k)[1];
// resource: size, header version 12, version, table offset 8, count; blocks on 16 bytes
function res(ver,bl){let p=16+bl.length*12;const at=bl.map(([,b])=>{p=(p+15)&~15;const a=p;p+=b.length;return a});const o=Buffer.alloc(p);o.writeUInt32LE(p,0);o.writeUInt16LE(12,4);o.writeUInt16LE(ver,6);o.writeUInt32LE(8,8);o.writeUInt32LE(bl.length,12);bl.forEach(([n,b],i)=>{const q=16+i*12;o.write(n,q,'latin1');o.writeUInt32LE(at[i]-q-4,q+4);o.writeUInt32LE(b.length,q+8);b.copy(o,at[i])});return o}
const out=[];
for(const n of ['hud_modifier_history','hud_personal_best','citadel_hud_top_bar_team']){const b=get('panorama/layout/'+n+'.vxml_c'),B=blocks(b),d=dec(B.LaCo),kids=f(f(f(d.root,'m_AST'),'m_pRoot'),'vecChildren');if(kids.t[0]!==24)throw 'children';
const i=kids.v.findIndex(x=>f(x,'eType').v==='STYLES');if(i<0||kids.v.some(x=>f(x,'eType').v==='SCRIPTS'))throw n;
kids.v.splice(i+1,0,obj([['eType',s('SCRIPTS')],['child',obj([['eType',s('INCLUDE')],['child',obj([['eType',s('REFERENCE_COMPILED')],['name',s(SCRIPT)]])],['sourceLineColumn',line(3,4)]])],['sourceLineColumn',line(2,3)]]));
const L=enc(d).buf;const back=JSON.stringify(dec(L).root);if(back!==JSON.stringify(d.root))throw 'roundtrip';
const o=res(b.readUInt16LE(6),[['RED2',B.RED2],['DATA',(()=>{const c=Buffer.alloc(6);c.writeUInt32LE(zlib.crc32(L),0);return c})()],['LaCo',L]]);out.push(['panorama/layout/'+n+'.vxml_c',o])}
const j=get('panorama/scripts/async.vts_c'),R=dec(blocks(j).RED2);for(const x of f(R.root,'m_InputDependencies').v){const r=f(x,'m_RelativeFilename');r.v=r.v.endsWith('.vts')?SCRIPT.slice(0,-2):SCRIPT.slice(0,-6)+'.js';if(!r.v.endsWith('.vjs'))f(x,'m_nFileCRC').v=zlib.crc32(src)|0}for(const x of f(R.root,'m_SpecialDependencies').v){f(x,'m_CompilerIdentifier').v='CompileJavaScript';const n=f(x,'m_String');if(n.v.startsWith('TypeScript'))n.v='JavaScript Compiler Version'}f(R.root,'m_SpecialDependencies').v.reverse();
out.push([SCRIPT,res(4,[['RED2',enc(R).buf],['DATA',src]])]);
// vpk v2, everything inside
let tree=[],data=[],off=0;const z=x=>Buffer.from(x+'\0');const by={};for(const[n,b]of out){const m=n.match(/^(.*)\/([^/]+)\.([^.]+)$/);((by[m[3]]??={})[m[1]]??=[]).push([m[2],b])}
for(const e in by){tree.push(z(e));for(const d in by[e]){tree.push(z(d));for(const[n,b]of by[e][d]){const h=Buffer.alloc(18);h.writeUInt32LE(zlib.crc32(b),0);h.writeUInt16LE(0x7fff,6);h.writeUInt32LE(off,8);h.writeUInt32LE(b.length,12);h.writeUInt16LE(0xffff,16);tree.push(z(n),h);data.push(b);off+=b.length}tree.push(z(''))}tree.push(z(''))}tree.push(z(''));
const T=Buffer.concat(tree),H=Buffer.alloc(28);H.writeUInt32LE(0x55aa1234,0);H.writeUInt32LE(2,4);H.writeUInt32LE(T.length,8);H.writeUInt32LE(off,12);const F=process.argv[2];fs.mkdirSync(path.dirname(F),{recursive:true});fs.writeFileSync(F,Buffer.concat([H,T,...data]));
// read it back the way any reader would
for(const e of ls(F)){const b=read(F,e),B=blocks(b);console.log(e.n,b.length,b.readUInt32LE(0)===b.length,Object.entries(B).map(([k,v])=>k+':'+v.length).join(' '),B.LaCo?dec(B.LaCo).str.includes(SCRIPT):B.DATA.equals(src))}
