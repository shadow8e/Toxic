// Real features and animated visuals, layered over the base screens.
const X={sizes:{},done:0,apps:[],ticks:{},start:[],pings:[],auto:false,err:''};
const IDS={'Temporary files':'temp','Recycle Bin':'bin','Windows Update downloads':'update','Delivery Optimization':'delivery','Shader caches':'shader','Thumbnail cache':'thumbs','Crash reports and dumps':'crash','Prefetch':'prefetch','DNS cache':'dns','Internet cache':'inet','Windows setup logs':'logs'};
const saved=JSON.parse(localStorage.getItem('ticks')||'{}');S.files.forEach(f=>{if(f.n in saved)f.t=saved[f.n]});
S.log=[];S.start=[];
const xb=(label,act,cls='',dis='')=>`<button class="${cls}" data-x="${act}" ${dis}>${label}</button>`;
const mb=b=>size(Math.round(b/1048576));

views.RAM=()=>`<div class="ram"><div class="left ${S.busy==='ram'?'busy':''}">
<svg class="iv" viewBox="0 0 200 190"><path d="M30 185V12H110M14 185H58" fill="none" stroke="#6b4a4f" stroke-width="5"/>
<circle cx="110" cy="16" r="7" fill="none" stroke="#FF2B3D" stroke-width="3"/><clipPath id="b"><rect x="72" y="25" width="76" height="82" rx="14"/></clipPath>
<g clip-path="url(#b)"><rect class="blood" x="70" y="${107-S.ram*.82}" width="80" height="90" fill="#B0001E"/></g>
<rect x="72" y="25" width="76" height="82" rx="14" fill="none" stroke="#FF2B3D" stroke-width="3"/><text x="110" y="74" text-anchor="middle" fill="#fff" font-size="24" font-weight="700">${S.ram}%</text>
<path d="M110 107V140M110 170V188" stroke="#B0001E" stroke-width="4"/><ellipse cx="110" cy="155" rx="11" ry="17" fill="none" stroke="#B98B90" stroke-width="2"/><ellipse cx="110" cy="166" rx="8" ry="4" fill="#B0001E"/><circle class="drop" cx="110" cy="143" r="4" fill="#FF2B3D"/></svg>
<p class="dim">${(S.total*S.ram/100).toFixed(1)} GB of ${S.total.toFixed(1)} GB</p>${btn('Clean RAM','ram','go',off())}<p class="dim">${esc(S.freed||'Ready')}</p></div>
<div>${[['auto','Auto clean above 80% (every 5 min at most)'],['deep','Deep clean (needs administrator)']].map(([k,l])=>`<label class="line"><span>${l}</span>${box(k,S[k],l)}</label>`).join('')}</div></div>`;

const VEIN='M4 30 C80 12 130 48 210 30 S350 14 430 32 S560 44 636 28 M90 24l25-18M180 36l30 18M290 24l22-19M390 27l28 22M500 39l20-24M570 38l30 14';
views.Cleanup=()=>{const total=S.files.filter(f=>f.t).reduce((a,f)=>a+(X.sizes[f.n]||0),0);
return `<div class="two">${S.files.map((f,i)=>item(f.n,(f.n in X.sizes?mb(X.sizes[f.n]):'Not scanned')+(f.check?' <b class="warn">Check first</b>':''),box('tick:files:'+i,f.t,f.n))).join('')}</div>
<div class="row">${xb('Scan','scan','go',off())}${S.confirm?`<span class="warn">Delete ticked items for good?</span>${xb('Delete','del','',off())}${xb('Keep','keep')}`:xb('Clean ticked','ask','',off(!Object.keys(X.sizes).length))}<b>${total?'You will free '+mb(total):esc(X.err)}</b></div>
<svg class="vein ${S.busy==='clean'?'flow':''}" viewBox="0 0 640 60" preserveAspectRatio="none"><path d="${VEIN}" stroke="#4a1018"/><path class="fill" d="${VEIN}" pathLength="100" stroke="#FF2B3D" style="stroke-dasharray:${X.done} 100;opacity:${X.done?1:0}"/></svg><div class="dim">${X.done}%</div>`};

async function sweep(del){if(S.busy)return;S.busy=del?'clean':'scan';X.err='';X.done=0;const list=S.files.filter(f=>!del||f.t);let freed=0;
for(const [i,f] of list.entries()){try{const n=await call('cleanup',{id:IDS[f.n],delete:del});freed+=n;X.sizes[f.n]=del?0:n}catch(e){X.err=String(e);break}X.done=Math.round((i+1)*100/list.length);render()}
S.busy='';if(del&&!X.err){X.err='Freed '+mb(freed)+'. Files in use or protected were left.';log(X.err)}render()}

const beatBox=()=>{const last=X.pings.at(-1),ms=last==null?'no reply':last+' ms',lost=X.pings.filter(p=>p==null).length;
const beat=[0,1,2,3,4,5,6,7].map(i=>`${i*100},50 ${i*100+35},50 ${i*100+42},${last==null?50:25} ${i*100+50},${last==null?50:82} ${i*100+58},50`).join(' ');
const p=N.apps.find(a=>a.name===N.sel);return sec(`${p?esc(title(p))+': down '+speed(p.down)+', up '+speed(p.up)+'. ':''}Ping ${X.pings.length?ms:'...'}, ${lost} lost of ${X.pings.length}`,`<div class="ekg"><svg viewBox="0 0 800 100" preserveAspectRatio="none" style="animation-duration:${last==null?4:Math.min(3,.6+last/100)}s"><polyline points="${beat}" fill="none" stroke="${last==null||last>100?'#FF9A2E':'#FF2B3D'}" stroke-width="2.5"/></svg></div><small>TCP connect time to 1.1.1.1</small>`)};

views.Startup=()=>sec('Starts with Windows',(X.err?`<p class="warn">${esc(X.err)}</p>`:'')+(X.start.length?X.start.map((a,i)=>item(a.name,esc(a.path),xb(a.on?'On':'Off','st:'+i,a.on?'on':''))).join(''):'<p class="dim">No registry startup entries found.</p>'));

const boost=()=>sec('Boost',xb('Scan open apps','apps','',off())+' '+xb('Close ticked apps','close','go',off(!X.apps.length))+(X.apps.map((n,i)=>S.white.includes(n)?'':item(n,'Open now',`<input type="checkbox" data-x="t:${i}" aria-label="${esc(n)}" ${X.ticks[n]?'checked':''}>`)).join('')||'<p class="dim">Apps are asked to close, so save your work first. Whitelisted apps are never listed.</p>'));
const home=views.Home;views.Home=()=>home().split('<section><h2>Boost')[0]+boost()+sec('Recent changes',S.log.slice(0,4).map(t=>item(t,'')).join('')||'<p class="dim">Nothing has been changed yet.</p>');
views.Settings=()=>sec('Settings',[['Start with Windows','boot',X.auto],['Keep on top','top',S.set.top]].map(([l,k,v])=>item(l,'',xb(v?'On':'Off',k,v?'on':''))).join(''))+sec('Tab order','<p class="dim">Drag a row, or use Move up.</p>'+S.set.order.map((n,i)=>`<div class="item" draggable="true" data-i="${i}"><span>☰ ${n}</span>${btn('Move up','up:'+i,'',i?'':'disabled')}</div>`).join('')+btn('Reset to default','rset'));

const loadStart=async()=>{X.start=await call('startup_list');render()};
document.addEventListener('click',async e=>{
 const tab=e.target.closest('[data-a]')?.dataset.a;
 if(tab==='tab:Startup'){X.err='';loadStart()}
 if(tab?.startsWith('tick:files'))localStorage.setItem('ticks',JSON.stringify(Object.fromEntries(S.files.map(f=>[f.n,f.t]))));
 const el=e.target.closest('[data-x]');if(!el)return;const [a,i]=el.dataset.x.split(':');
 try{
  if(a==='scan')return sweep(false);
  if(a==='del'){S.confirm=false;return sweep(true)}
  if(a==='ask')S.confirm=true;else if(a==='keep')S.confirm=false;
  else if(a==='t')X.ticks[X.apps[i]]=el.checked;
  else if(a==='apps'){X.apps=await call('open_apps');X.ticks={}}
  else if(a==='close'){const names=X.apps.filter(n=>X.ticks[n]);const n=await call('close_apps',{names,whitelist:S.white});S.msg=`Asked ${n} window(s) to close.`;log(S.msg);X.apps=[];X.ticks={}}
  else if(a==='st'){const s=X.start[i];X.err='';await call('startup_set',{name:s.name,machine:s.machine,on:!s.on});return loadStart()}
  else if(a==='boot')X.auto=await call('autostart',{on:!X.auto});
  else if(a==='top'){await window.__TAURI__.window.getCurrentWindow().setAlwaysOnTop(!S.set.top);S.set.top=!S.set.top}
 }catch(err){X.err=S.msg=String(err)}
 render()});
call('autostart',{on:null}).then(v=>X.auto=v).catch(()=>{});
setInterval(async()=>{if(document.hidden||S.tab!=='Network')return;X.pings=[...X.pings.slice(-29),await call('ping')];const k=document.getElementById('ekg');if(k)k.innerHTML=beatBox()},3000);
document.head.insertAdjacentHTML('beforeend',`<style>.iv{height:200px;width:100%}.blood{transition:y 1s}.drop{animation:fall 1.6s ease-in infinite}.busy .drop{animation-duration:.4s}@keyframes fall{0%{transform:scale(.3);opacity:1}80%{transform:translateY(22px);opacity:1}100%{transform:translateY(22px);opacity:0}}
.ekg{overflow:hidden}.ekg svg{width:160%;height:90px;animation:beat 1.5s linear infinite}@keyframes beat{to{transform:translateX(-12.5%)}}
.vein{height:50px;fill:none;stroke-width:4;stroke-linecap:round;margin-top:8px}.flow .fill{filter:drop-shadow(0 0 4px #FF2B3D);animation:throb .7s ease-in-out infinite alternate}@keyframes throb{to{stroke-width:8}}</style>`);
render();
