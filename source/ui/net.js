// Network screen: real apps, upload limits, suspend and Windows Update block.
const N={apps:[],up:{},sus:{},wu:false,all:0,busy:false,note:''};
const RATES=[0,1,5,20];
const rate=(id,v)=>`<select data-n="${id}" aria-label="Upload limit" ${N.busy?'disabled':''}>${RATES.map(r=>`<option value="${r}" ${r===v?'selected':''}>${r?r+' Mbit/s':'No limit'}</option>`).join('')}</select>`;
const nb=(label,act,cls='')=>`<button class="${cls}" data-n="${act}" ${N.busy?'disabled':''}>${label}</button>`;
views.Network=()=>`<div id="ekg">${beatBox()}</div>`+sec('Apps',`<div class="row">${nb('Refresh','refresh')}<small>Upload limit for all</small>${rate('all',N.all)}${nb(N.wu?'Windows Update blocked':'Block Windows Update','wu',N.wu?'on':'')}${nb('Reset limits','reset')}</div><p class="warn">${esc(N.note||'Needs Run as administrator. Everything is lifted when Toxic closes.')}</p>`+
(N.apps.map((a,i)=>item(a.name,a.connections+' open connection(s)',S.white.includes(a.name)?'<small>Whitelisted</small>':`<small>Up</small>${rate(i,N.up[a.name]||0)}${nb(N.sus[a.name]?'Resume':'Suspend','sus:'+i,N.sus[a.name]?'on':'')}`)).join('')||'<p class="dim">Press Refresh to list connected apps.</p>'));
async function act(job){if(N.busy)return;N.busy=true;N.note='Working...';render();try{await job();N.note=''}catch(e){N.note=String(e)}N.busy=false;render()}
const refresh=()=>act(async()=>{const now=await call('net_apps');const held=N.apps.filter(a=>N.sus[a.name]&&!now.some(n=>n.name===a.name));N.apps=[...held,...now]});
const limit=async(a,mbit)=>{await call('upload_limit',{name:a.name,mbit,whitelist:S.white});N.up[a.name]=mbit};
const clear=()=>{N.up={};N.sus={};N.wu=false;N.all=0};
document.addEventListener('click',e=>{
 if(e.target.closest('[data-a="tab:Network"]'))return refresh();
 if(e.target.closest('[data-a="rlim"]'))return;
 const el=e.target.closest('button[data-n]');if(!el)return;const [a,i]=el.dataset.n.split(':');
 if(a==='refresh')refresh();
 else if(a==='reset')act(async()=>{await call('reset_limits');clear()});
 else if(a==='wu')act(async()=>{await call('block_updates',{on:!N.wu});N.wu=!N.wu});
 else if(a==='sus')act(async()=>{const p=N.apps[i],on=!N.sus[p.name];await call('suspend',{name:p.name,path:p.path,on,whitelist:S.white});N.sus[p.name]=on;log((on?'Suspended ':'Resumed ')+p.name)})});
document.addEventListener('change',e=>{const el=e.target.closest('select[data-n]');if(!el)return;const v=+el.value,id=el.dataset.n;
 if(id==='all')act(async()=>{for(const a of N.apps)if(!S.white.includes(a.name))await limit(a,v);N.all=v});
 else act(()=>limit(N.apps[id],v))});
// Whitelisting an app lifts anything already set on it.
const known=new Set(S.white);
setInterval(()=>{for(const n of S.white)if(!known.has(n)){known.add(n);const a=N.apps.find(a=>a.name===n);if(a)act(async()=>{if(N.up[n])await limit(a,0);if(N.sus[n]){await call('suspend',{name:n,path:a.path,on:false,whitelist:[]});N.sus[n]=false}})}for(const n of known)if(!S.white.includes(n))known.delete(n)},1000);
