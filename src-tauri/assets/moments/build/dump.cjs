const {ls,read}=require('./vpkls.cjs');const G='D:/SteamLibrary/steamapps/common/Deadlock/game/citadel/',A=G+'addons/';
const blocks=b=>{const o={};for(let i=0;i<b.readUInt32LE(12);i++){const p=16+i*12;const s=p+4+b.readUInt32LE(p+4);o[b.toString('latin1',p,p+4)]=b.subarray(s,s+b.readUInt32LE(p+8))}return o};
module.exports={blocks,G,A};
if(require.main===module){const txt=b=>b.toString('latin1').replace(/[^\x20-\x7e]+/g,' ');
const g=ls(G+'pak01_dir.vpk');for(const n of ['hud_kill_hype','hud_data_feed','citadel_hud_data_feed_info','base_hud','citadel_hud_top_bar_player_details']){const e=g.find(e=>e.n==='panorama/layout/'+n+'.vxml_c');const B=blocks(read(G+'pak01_dir.vpk',e));console.log('==',n,Object.entries(B).map(([k,v])=>k+':'+v.length).join(' '));const d=B.LaCo||B.DATA;console.log(d.subarray(0,48).toString('hex'));console.log(txt(d))}
const f=A+'713505_Good-Game-After-Death.vpk';for(const e of ls(f).filter(e=>/vjs_c$/.test(e.n))){const B=blocks(read(f,e));console.log('==JS',e.n,Object.entries(B).map(([k,v])=>k+':'+v.length+':'+v.subarray(0,16).toString('hex')).join(' '))}
const j=blocks(read(f,ls(f).find(e=>/after_death/.test(e.n)))).DATA.toString('utf8');console.log(j.split('\n').filter(l=>/dead|death|alive|respawn/i.test(l)).slice(0,20).join('\n'))}
