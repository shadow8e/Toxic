// Network screen: app table with a details panel.
const N={apps:[],info:{},sel:'',q:'',filter:'Online',sort:'name',tick:{},up:{},down:{},prio:{},others:1,shaper:'',sent:'',sus:{},wu:false,busy:false,note:'',traced:true};
const U={dnl:'Mbps',upl:'Mbps',oth:'Mbps'},per=k=>U[k]==='Kbps'?.001:1;
const field=(k,v,ph)=>`<span class="unit"><input id="${k}" type="number" min="0" step="any" placeholder="${ph}" value="${v?+(v/per(k)).toFixed(3):''}" ${N.busy?'disabled':''}><select data-unit="${k}" aria-label="Unit">${['Kbps','Mbps'].map(u=>`<option ${U[k]===u?'selected':''}>${u}</option>`).join('')}</select></span>`;
const speed=b=>!N.traced?'-':b>=1048576?(b/1048576).toFixed(1)+' MB/s':b>=1024?(b/1024).toFixed(0)+' KB/s':b+' B/s';
const nb=(label,act,cls='',dis=N.busy)=>`<button class="${cls}" data-n="${act}" ${dis?'disabled':''}>${label}</button>`;
const title=a=>N.info[a.path]?.[0]||a.name;
const icon=a=>N.info[a.path]?.[2]?`<img alt="" src="data:image/png;base64,${N.info[a.path][2]}">`:'<img alt="">';
function table(){const q=N.q.toLowerCase();
 const rows=N.apps.filter(a=>(N.filter==='All'||(N.filter==='Online')===!!a.pids.length)&&title(a).toLowerCase().includes(q))
  .sort((a,b)=>N.sort==='name'?title(a).localeCompare(title(b)):b[N.sort]-a[N.sort]);
 const head=(l,k)=>`<th><button data-n="sort:${k}">${l}${N.sort===k?' ▴':''}</button></th>`;
 const dots=a=>[N.down[a.name],N.up[a.name],(N.prio[a.name]??1)!==1,N.sus[a.name]].map(v=>`<i class="${v?'lit':''}"></i>`).join('');
 return `<table><tr><th><input type="checkbox" id="tkall" aria-label="Select all" ${rows.length&&rows.every(a=>N.tick[a.name])?'checked':''}></th>${head('Name','name')}${head('DL Rate','down')}${head('UL Rate','up')}<th>Rules</th></tr><tr><td></td><td><b>This PC</b></td><td>${(S.live.Down||0).toFixed(1)} Mbit/s</td><td>${(S.up||0).toFixed(1)} Mbit/s</td><td></td></tr>`+
 rows.map(a=>`<tr class="${N.sel===a.name?'sel':''}" data-n="pick:${N.apps.indexOf(a)}" tabindex="0"><td><input type="checkbox" data-tk="${esc(a.name)}" aria-label="Tick" ${N.tick[a.name]?'checked':''}></td><td><span class="${a.pids.length?'dot on':'dot'}"></span>${icon(a)}${esc(title(a))}</td><td>${speed(a.down)}</td><td>${speed(a.up)}</td><td>${dots(a)}</td></tr>`).join('')+'</table>'}
function panel(){const a=N.apps.find(a=>a.name===N.sel);if(!a)return '<p class="dim">Click an app to see its details and limits.</p>';
 const white=S.white.includes(a.name),row=(k,v)=>`<dt>${k}</dt><dd>${v}</dd>`;
 return `<h2>${esc(title(a))}</h2><dl>${row('Name',esc(a.name)+'.exe')}${row('Version',esc(N.info[a.path]?.[1]||'-'))}${row('Processes',a.pids.length?`${a.pids.length} running (PID ${a.pids.join(', ')})`:'Not running')}${row('Location',esc(a.path))}</dl>`+
 (white?'<p class="warn">Whitelisted: never limited.</p>':`<h3>Limit</h3><label class="line">Download${field('dnl',N.down[a.name],'no limit')}</label><label class="line">Upload${field('upl',N.up[a.name],'no limit')}</label><h3>Priority</h3><div class="prio">${['Low','Normal','High','Critical'].map((p,i)=>nb(p,'prio:'+i,(N.prio[a.name]??1)===i?'on':'')).join('')}</div><label class="line">Others get${field('oth',N.others,'')}</label>${nb(N.sus[a.name]?'Resume internet':'Suspend internet','sus',N.sus[a.name]?'go wide':'wide')}`)}
views.Network=()=>`<div id="ekg">${beatBox()}</div><div class="row bar"><input data-n="search" aria-label="Search" placeholder="Search" value="${esc(N.q)}">${['All','Online','Offline'].map(f=>nb(f,'f:'+f,N.filter===f?'on':'',false)).join('')}<span style="flex:1"></span>${nb('Add .exe','add')}${nb('Suspend','all:1')}${nb('Resume','all:0')}${nb(N.wu?'Updates blocked':'Block updates','wu',N.wu?'on':'')}${nb('Reset limits','reset')}</div><p class="warn">${esc(N.note||(N.shaper||(N.traced?'While a higher priority app is busy, apps below it share the "Others get" speed (Mbit/s).':'Run as administrator to see speeds and change limits.')))}</p><div class="split"><div id="tbl">${table()}</div><aside id="side">${panel()}</aside></div>`;
const draw=()=>{if(S.tab!=='Network')return;const t=$('tbl');if(!t)return;t.innerHTML=table();if(!['upl','dnl','oth'].includes(document.activeElement?.id))$('side').innerHTML=panel()};
let loading=false,queue=Promise.resolve();
async function info(a){if(a.path in N.info)return;N.info[a.path]=null;N.info[a.path]=(await call('app_info',{path:a.path})).split('|');draw()}
async function refresh(){if(loading)return;loading=true;try{const r=await call('net_apps');N.traced=r.traced;if(N.shaper!==r.shaper){N.shaper=r.shaper;if(!N.busy&&!['upl','dnl','oth','q'].includes(document.activeElement?.id)&&document.activeElement?.dataset.n!=='search')setTimeout(render)}
 const now=r.apps,old=N.apps.filter(a=>!now.some(n=>n.name===a.name)).map(a=>({...a,pids:[],down:0,up:0}));N.apps=[...now,...old];
 for(const a of now)queue=queue.then(()=>info(a)).catch(()=>{});draw()}catch(e){N.note=String(e)}loading=false}
async function act(job){if(N.busy)return;N.busy=true;N.note='Working...';render();try{await job();N.note=''}catch(e){N.note=String(e)}N.busy=false;render()}
const suspendApp=async(a,on)=>{await call('suspend',{name:a.name,path:a.path,on,whitelist:on?S.white:[]});N.sus[a.name]=on;log((on?'Suspended ':'Resumed ')+a.name)};
const rules=()=>[...new Set([...Object.keys(N.down),...Object.keys(N.up),...Object.keys(N.prio)])].map(name=>({name,down:N.down[name]||0,up:N.up[name]||0,prio:N.prio[name]??1}));
const apply=async()=>{const args={rules:rules(),others:N.others,whitelist:S.white};await call('set_rules',args);N.sent=JSON.stringify(args.whitelist)};
document.addEventListener('click',e=>{
 if(e.target.closest('[data-a="tab:Network"]'))return refresh();
 const el=e.target.closest('[data-n]');if(!el||el.tagName==='INPUT')return;const [a,i]=el.dataset.n.split(':');
 if(a==='pick'){N.sel=N.apps[i].name;draw()}
 else if(a==='sort'){N.sort=i;draw()}
 else if(a==='f'){N.filter=i;render()}
 else if(a==='sus')act(()=>{const p=N.apps.find(a=>a.name===N.sel);return suspendApp(p,!N.sus[p.name])});
 else if(a==='all')act(async()=>{const on=i==='1';for(const p of N.apps)if(N.tick[p.name]&&!S.white.includes(p.name)&&!!N.sus[p.name]!==on)await suspendApp(p,on)});
 else if(a==='prio')act(async()=>{N.prio[N.sel]=+i;await apply()});
 else if(a==='add')act(async()=>{const path=await call('pick_exe');if(!path)return;const name=path.split('\\').pop().replace(/\.exe$/i,'');if(!N.apps.some(a=>a.name===name)){const p={name,path,pids:[],down:0,up:0};N.apps.push(p);await info(p)}N.sel=name;N.filter='All'});
 else if(a==='wu')act(async()=>{await call('block_updates',{on:!N.wu});N.wu=!N.wu});
 else if(a==='reset')act(async()=>{await call('reset_limits');N.up={};N.down={};N.prio={};N.sus={};N.wu=false})});
document.addEventListener('input',e=>{if(e.target.dataset.n==='search'){N.q=e.target.value;draw()}});
document.addEventListener('change',e=>{const id=e.target.id;if(!['upl','dnl','oth'].includes(id))return;const v=Math.max(0,+e.target.value||0)*per(id);e.target.blur();
 act(async()=>{if(id==='oth')N.others=v||1;else(id==='upl'?N.up:N.down)[N.sel]=v;await apply()})});
// Whitelisting an app lifts anything already set on it.
setInterval(()=>{const a=N.apps.find(a=>S.white.includes(a.name)&&N.sus[a.name]);
 if(a)act(()=>suspendApp(a,false));else if(rules().length&&N.sent!==JSON.stringify(S.white))act(apply);else if(!document.hidden&&S.tab==='Network')refresh()},3000);
document.head.insertAdjacentHTML('beforeend',`<style>#ekg section{padding:4px 10px;margin-bottom:6px}#ekg h2,#ekg small{display:inline;font-size:12px;margin-right:8px}#ekg .ekg svg{height:32px;display:block}
.bar{gap:4px;flex-wrap:nowrap}.bar button,.bar input{padding:4px 8px;font-size:12px}.bar input{width:130px}#ekg+.bar+p{margin:5px 0;font-size:12px}
.split{display:grid;grid-template-columns:minmax(0,1fr) 240px;gap:8px;height:calc(100% - 118px)}#tbl,#side{overflow:auto;background:var(--bg);border-radius:6px}#side{padding:10px;font-size:12px}
table{width:100%;border-collapse:collapse;font-size:12px}th,td{padding:4px 6px;text-align:left;white-space:nowrap}th{border-bottom:1px solid var(--line)}th button{background:none;border:0;padding:2px;color:var(--dim)}td:first-child{max-width:220px;overflow:hidden;text-overflow:ellipsis}tr[data-n]{cursor:pointer}tr.sel{background:var(--deep)}
td img{width:16px;height:16px;vertical-align:-3px;margin:0 6px}td img:not([src]){visibility:hidden}.dot{display:inline-block;width:6px;height:6px;border-radius:50%;background:var(--line)}.dot.on{background:#7CFC5A}td i{display:inline-block;width:5px;height:5px;border-radius:50%;background:var(--line);margin-right:6px}td i.lit{background:var(--hot)}
#side h2{color:var(--hot);font-size:14px}#side h3{font-size:12px;border-bottom:1px solid var(--line);margin:10px 0 4px}#side dl{display:grid;grid-template-columns:62px minmax(0,1fr);gap:3px 6px;margin:0}#side dt{color:var(--dim)}#side dd{margin:0;overflow-wrap:anywhere}#side .line{display:flex;justify-content:space-between;align-items:center;padding:3px 0}#side input{width:110px;padding:3px 6px}.prio{display:flex;gap:3px;margin-bottom:8px}.prio button{flex:1;padding:3px 0;font-size:11px}.wide{width:100%}#ekg small{display:none}#side{padding:6px 10px}#side h2{margin:0 0 3px}#side h3{margin:5px 0 2px}#side dl{gap:1px 6px}#side .line{padding:1px 0}.prio{margin-bottom:4px}#ekg .ekg svg{height:24px}.split{height:calc(100% - 100px)}</style>`);
