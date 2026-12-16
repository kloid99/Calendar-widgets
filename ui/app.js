{
const SRV='Notion',T_LIST='notion-calendar-list-events',T_UPD='notion-calendar-update-events',T_NEW='notion-calendar-create-events',T_DEL='notion-calendar-cancel-events';
const TZ=Intl.DateTimeFormat().resolvedOptions().timeZone||'Asia/Seoul';
const $=s=>document.querySelector(s);
const F=id=>document.getElementById(id);
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const store={get(k,d){try{const v=localStorage.getItem('ncw.'+k);return v==null?d:JSON.parse(v)}catch(e){return d}},set(k,v){try{localStorage.setItem('ncw.'+k,JSON.stringify(v))}catch(e){}}};
const pad=n=>String(n).padStart(2,'0');
const ymd=d=>`${d.getFullYear()}-${pad(d.getMonth()+1)}-${pad(d.getDate())}`;
const parseYmd=s=>{const [y,m,d]=String(s).split('-').map(Number);return new Date(y,m-1,d)};
const addDays=(d,n)=>{const x=new Date(d);x.setDate(x.getDate()+n);return x};
const sod=d=>new Date(d.getFullYear(),d.getMonth(),d.getDate());
const som=d=>new Date(d.getFullYear(),d.getMonth(),1);
const offs=d=>{const o=-d.getTimezoneOffset(),a=Math.abs(o);return (o>=0?'+':'-')+pad(Math.floor(a/60))+':'+pad(a%60)};
const isoLocal=d=>`${ymd(d)}T${pad(d.getHours())}:${pad(d.getMinutes())}:00${offs(d)}`;
const hm=d=>`${pad(d.getHours())}:${pad(d.getMinutes())}`;
const DOW=['일','월','화','수','목','금','토'];
const PAL=['#d44c47','#2383e2','#0f7b6c','#d9730d','#9065b0','#c14c8a','#337ea9','#787774'];
const PAL_NAME=['빨강','파랑','초록','주황','보라','분홍','청록','회색'];
const MSG={not_configured:'Notion이나 Google 캘린더를 연결하면 일정이 여기에 나와요.',notion_auth:'Notion 토큰이 올바르지 않거나 만료됐어요. 연결 설정에서 다시 넣어 주세요.',google_auth:'Google 로그인이 만료됐어요. 연결 설정에서 다시 로그인해 주세요.',offline:'인터넷에 연결할 수 없어요.',rate_limited:'요청이 많아 잠시 쉬는 중이에요.'};
const RETRACT=new Set(['not_configured','notion_auth','google_auth']);
const NEEDS_SETUP=new Set(['not_configured','notion_auth','google_auth']);
// ---------- 백엔드 연결 (Tauri) ----------
const TAURI=window.__TAURI__||null;
const invoke=(cmd,args)=>TAURI?TAURI.core.invoke(cmd,args):Promise.reject({code:'none',message:'앱 안에서 실행해야 캘린더를 불러올 수 있어요.'});
const cacheKey=inp=>'cache.'+inp.timeMin.slice(0,10)+'.'+inp.timeMax.slice(0,10);
// 예전 화면 코드가 쓰던 watchTool/callTool/invalidate 모양을 그대로 흉내 내서, 아래 달력 코드는 거의 바꾸지 않았다.
const backend={
  watchTool(_s,_t,inp,cb,opt){
    let dead=false;const key=cacheKey(inp);
    const c=store.get(key,null);if(c&&c.payload)cb({type:'data',result:{payload:c.payload,cache:{storedAt:c.at}}});
    const run=()=>invoke('cal_list',{timeMin:inp.timeMin,timeMax:inp.timeMax}).then(p=>{if(dead)return;store.set(key,{at:Date.now(),payload:p});cb({type:'data',result:{payload:p}})},err=>{if(!dead)cb({type:'error',error:err})});
    run();const t=setInterval(run,(opt&&opt.refetchInterval)||300000);
    return ()=>{dead=true;clearInterval(t)};
  },
  callTool(_s,tool,inp){return invoke({[T_NEW]:'cal_create',[T_UPD]:'cal_update',[T_DEL]:'cal_delete'}[tool],{input:inp})},
  async invalidate(){}
};

let today=sod(new Date());
const st={month:som(today),sel:ymd(today),cals:[],events:[],at:null,err:null,loading:true};
let hidden=new Set(store.get('hidden',[]));
// theme: 'system' follows Windows (color-scheme: light dark); 'light'/'dark' force one
let curTheme=store.get('theme','system');
// clock: '12' = 오전/오후, '24' = 24시간
let curClock=store.get('clock','12')==='24'?'24':'12';
const tf=d=>{const h=d.getHours(),m=pad(d.getMinutes());if(curClock==='24')return `${pad(h)}:${m}`;return `${h<12?'오전':'오후'} ${h%12||12}:${m}`};
function tpBuild(sp){
  const id=sp.dataset.for,v=F(id).value||'09:00',[H,M]=v.split(':').map(Number),dis=F(id).disabled?' disabled':'';
  const mins=[];for(let i=0;i<60;i+=5)mins.push(i);if(!mins.includes(M))mins.push(M),mins.sort((a,b)=>a-b);
  const mo=mins.map(i=>`<option value="${i}"${i===M?' selected':''}>${pad(i)}분</option>`).join('');
  let hh;
  if(curClock==='24')hh=`<select data-p="h24" aria-label="시"${dis}>${[...Array(24).keys()].map(i=>`<option value="${i}"${i===H?' selected':''}>${pad(i)}시</option>`).join('')}</select>`;
  else hh=`<select data-p="ap" aria-label="오전/오후"${dis}><option value="0"${H<12?' selected':''}>오전</option><option value="12"${H>=12?' selected':''}>오후</option></select><select data-p="h12" aria-label="시"${dis}>${[12,1,2,3,4,5,6,7,8,9,10,11].map(i=>`<option value="${i%12}"${i%12===H%12?' selected':''}>${i}시</option>`).join('')}</select>`;
  sp.innerHTML=hh+`<select data-p="m" aria-label="분"${dis}>${mo}</select>`;
}
function tpRead(sp){const g=k=>{const x=sp.querySelector(`[data-p=${k}]`);return x?+x.value:0};const h=curClock==='24'?g('h24'):g('ap')+g('h12');F(sp.dataset.for).value=`${pad(h)}:${pad(g('m'))}`}
function tpAll(){for(const sp of document.querySelectorAll('.tp'))tpBuild(sp)}
document.addEventListener('change',e=>{const sp=e.target.closest&&e.target.closest('.tp');if(sp)tpRead(sp)});
const theme=()=>curTheme==='light'||curTheme==='dark'?curTheme:'system';
const DESIGNS=[['base','기본','흰 바탕에 얇은 칸선. 가장 담백해요'],['a','유리','반투명한 달력 판, 파란 강조색'],['b','선','칸선 없이 가로줄만. 오늘은 빨간 줄로 표시해요'],['c','유리와 선','은은한 색 번짐 위에 가로줄 달력'],['sunset','노을','코랄에서 분홍으로 번지는 바탕, 둥근 일정'],['mint','민트 소다','청록 바탕에 둥근 흰 칸'],['aurora','오로라','어두운 남보라 바탕에 빛이 번져요'],['pop','팝 블록','원색과 굵은 테두리, 꽉 찬 색 일정']];
let curDesign=store.get('design','base');if(!DESIGNS.some(d=>d[0]===curDesign))curDesign='base';
function applyTheme(){const t=theme(),r=document.documentElement;if(t==='system')delete r.dataset.theme;else r.dataset.theme=t;if(curDesign==='base')delete r.dataset.design;else r.dataset.design=curDesign}
applyTheme();
// 업데이트 시각은 새로고침 버튼이나 5분 자동 새로고침 때만 바뀜 (월 이동으로는 안 바뀜)
let syncReq=true;
let mcp=null,unwatch=null,busy=false,cur=null,appCfg=null;
const pending=new Map(); // 저장 중이거나 방금 저장한 변경

function range(){const a=addDays(st.month,-st.month.getDay());const days=new Date(st.month.getFullYear(),st.month.getMonth()+1,0).getDate();const weeks=Math.ceil((st.month.getDay()+days)/7);return {a,weeks,b:addDays(a,weeks*7)}}
function input(){const r=range();return {timeMin:isoLocal(r.a),timeMax:isoLocal(r.b),timeZone:TZ}}

function norm(ev,cal){
  const p=ev.period||{};const all=p.type==='DATE';let s,e;
  if(all){s=parseYmd(p.start&&p.start.date);e=p.end&&p.end.date?parseYmd(p.end.date):addDays(s,1);if(e<=s)e=addDays(s,1)}
  else{s=new Date(p.start&&p.start.dateTime);e=new Date((p.end&&p.end.dateTime)||(p.start&&p.start.dateTime));if(e<s)e=s}
  return {id:ev.eventId,cal,summary:ev.summary||'(제목 없음)',s,e,all,rec:!!ev.isRecurring,done:typeof ev.done==='boolean'?ev.done:null,meet:!!ev.isMeeting,url:typeof ev.webUrl==='string'&&ev.webUrl.startsWith('https://')?ev.webUrl:'',loc:typeof ev.location==='string'?ev.location:null,desc:typeof ev.description==='string'?ev.description:null,sc:HEX.test(ev.color||'')?ev.color.toLowerCase():null,master:typeof ev.recurringEventId==='string'?ev.recurringEventId:null};
}
// 캘린더 색: 직접 고른 색 > 'google'(Google에서 쓰는 색) > 자동 배정
let colors=store.get('colors',{});
// 일정마다 고른 색.
// 색을 저장할 수 있는 캘린더(내 Google 캘린더, '위젯 색' 속성이 있는 Notion DB)는 일정 자체에 저장해서 다른 기기에서도 같은 색이 보인다(e.sc).
// 그 밖의 캘린더(읽기 전용 등)는 예전처럼 이 PC에만 저장한다(evColors). 예전에 이 PC에 저장한 색은 처음 불러올 때 서버로 옮긴다.
// 서버에 아직 못 올린 색은 colorQ에 두고 화면에 먼저 보여 준 뒤, 다음 새로고침 때 다시 올린다.
const HEX=/^#[0-9a-f]{6}$/i;
let evColors=store.get('evColors',{});
let colorQ=store.get('colorQ',{}); // key -> {a:accountId,c:calendarId,id:eventId,hex:'#rrggbb'|null}
const evKey=e=>e.cal.key+'/'+e.id;
const baseId=e=>e.master||String(e.id).replace(/_\d{8}(T\d{6}Z)?$/,'');
const baseKey=e=>e.cal.key+'/'+baseId(e);
const ckey=e=>e.rec?baseKey(e):evKey(e); // 반복 일정은 원본 일정 하나에 저장
const localCol=e=>evColors[evKey(e)]||evColors[baseKey(e)]||null;
const queued=e=>colorQ[evKey(e)]||colorQ[baseKey(e)];
// 지금 보여 줄 '직접 고른 색'(없으면 null)
function ownCol(e){const q=queued(e);if(q)return q.hex;if(e.cal.sync&&e.sc)return e.sc;return localCol(e)}
const ecol=e=>ownCol(e)||e.cal.color;
function saveColors(){store.set('evColors',evColors);store.set('colorQ',colorQ)}
// 일정 하나의 색을 저장 (null=캘린더 색으로). 반복 일정은 원본 id 기준으로 모든 날짜에 적용한다.
function queueColor(e,hex){const k=ckey(e);
  delete evColors[evKey(e)];delete evColors[baseKey(e)];delete colorQ[evKey(e)];delete colorQ[baseKey(e)];
  colorQ[k]={a:e.cal.accountId,c:e.cal.calendarId,id:e.rec?baseId(e):e.id,hex:hex||null}}
function commitColor(e,hex){
  if(e.cal.sync){queueColor(e,hex);saveColors();render();flushColors();return}
  const k=evKey(e),b=baseKey(e);
  if(e.rec){if(k!==b)delete evColors[k];if(hex)evColors[b]=hex;else delete evColors[b]}
  else{if(b!==k)delete evColors[b];if(hex)evColors[k]=hex;else delete evColors[k]}
  saveColors();render()}
const KEEP_TRYING=new Set(['offline','rate_limited','google_auth','notion_auth','none']);
let flushing=false;
// 못 올린 색을 Google·Notion에 올린다. 인터넷·로그인 문제면 남겨 두고 다음에 다시, 그 밖의 거절이면 이 PC에만 저장한다.
async function flushColors(){
  if(flushing||!TAURI)return;flushing=true;let changed=false;
  try{for(const k of Object.keys(colorQ)){const q=colorQ[k];if(!q)continue;
    const cal=st.cals.find(c=>c.accountId===q.a&&c.calendarId===q.c);
    if(cal&&!cal.sync){if(q.hex)evColors[k]=q.hex;delete colorQ[k];changed=true;continue}
    if(!cal)continue; // 지금 목록에 없는 캘린더는 다음에
    try{await invoke('cal_update',{input:{timeZone:TZ,updates:[{updateType:'UPDATE',event:{calendar:{accountId:q.a,calendarId:q.c},eventId:q.id},update:{color:q.hex}}]}});
      if(colorQ[k]===q){delete colorQ[k];for(const e of st.events)if(ckey(e)===k||evKey(e)===k)e.sc=q.hex}changed=true}
    catch(err){const code=err&&err.code;if(KEEP_TRYING.has(code))break;
      if(colorQ[k]===q){if(q.hex)evColors[k]=q.hex;delete colorQ[k];changed=true}}
  }}finally{flushing=false;if(changed){saveColors();render()}}
}
// 새로 불러온 일정에 맞춰 색을 정리한다: 서버에 색이 있으면 그것을 따르고, 없으면 이 PC에 있던 예전 색을 서버로 옮긴다.
function migrateColors(){let changed=false;
  for(const e of st.events){if(!e.cal.sync||queued(e))continue;const l=localCol(e);if(!l)continue;
    if(!e.sc)queueColor(e,l);else{delete evColors[evKey(e)];delete evColors[baseKey(e)]}changed=true}
  if(changed)saveColors();
  if(Object.keys(colorQ).length)flushColors()}
const pickColor=(key,g,def)=>{const v=colors[key];return HEX.test(v||'')?v:(v==='google'&&HEX.test(g||'')?g:def)};
const calOf=(a,c,color)=>({key:a.accountId+'|'+c.calendarId,gColor:HEX.test(c.color||'')?c.color:'',defColor:color,accountId:a.accountId,calendarId:c.calendarId,name:c.name||c.calendarId,provider:a.providerName||'',email:a.email||'',ro:!!c.isReadOnly||(a.capabilities&&a.capabilities.writeEvents===false),noLoc:c.hasLocation===false,noDesc:c.hasDescription===false,hasDone:!!c.hasDone,sync:!(!!c.isReadOnly||(a.capabilities&&a.capabilities.writeEvents===false))&&(a.providerName==='google'||(a.providerName==='notion'&&c.hasColor===true)),color:pickColor(a.accountId+'|'+c.calendarId,c.color,color)});
function ingest(r){
  let p=r&&r.payload;if(typeof p==='string'){try{p=JSON.parse(p)}catch(e){}}
  if(!p||!Array.isArray(p.accounts)){st.loading=false;st.err={code:'shape',message:'캘린더 응답을 읽지 못했어요.'};render();return}
  const cals=[],evs=[];let i=0;
  for(const a of p.accounts)for(const c of a.calendars||[]){
    const cal=calOf(a,c,PAL[i++%PAL.length]);
    cals.push(cal);for(const e of c.events||[])evs.push(norm(e,cal));
  }
  // 방금 바꾼 완료·날짜는, 새 응답이 오기 전의 저장본이 되돌려 놓지 않게 덮어쓴다.
  if(r.cache){for(const e of evs){const p=pending.get(e.cal.key+'/'+e.id);if(p)Object.assign(e,p)}}else pending.clear();
  st.cals=cals;st.events=evs;{const t=(r.cache&&r.cache.storedAt)||Date.now();if(!st.at||syncReq||(t>st.at&&t-st.at>=290000)){st.at=t;if(!r.cache)syncReq=false}}st.err=null;st.warn=typeof p.warn==='string'&&p.warn?p.warn:null;if(!r.cache)st.loading=false;render();
  if(!r.cache)migrateColors();
}
function onErr(err){
  const code=(err&&err.code)||'upstream_error';st.loading=false;
  if(RETRACT.has(code))st.events=[];
  let m=MSG[code]||'캘린더를 불러오지 못했어요.';
  if(!MSG[code]&&err&&err.message)m=err.message;
  st.err={code,message:m};render();
}
function watch(){
  render();
  if(!mcp)return;
  if(unwatch)unwatch();
  st.loading=true;render();
  unwatch=mcp.watchTool(SRV,T_LIST,input(),ev=>{ev.type==='data'?ingest(ev.result):onErr(ev.error)},{cache:{staleTime:60000,gcTime:86400000},refetchInterval:300000});
}
async function refresh(){if(!mcp)return;syncReq=true;soonAt=0;try{await mcp.invalidate(SRV,T_LIST)}catch(e){}watch()}

const writable=()=>st.cals.filter(c=>!c.ro);
function defCal(){const w=writable();const k=store.get('defCal',null);return w.find(c=>c.key===k)||w.find(c=>c.provider==='notion'&&c.name==='오늘 할 일')||w.find(c=>c.provider==='notion')||w[0]||null}
function onDay(d){const a=sod(d),b=addDays(a,1);return st.events.filter(e=>!hidden.has(e.cal.key)&&(e.s<b&&(e.e>a||(+e.e===+e.s&&e.s>=a)))).sort((x,y)=>(y.all-x.all)||(x.s-y.s)||x.summary.localeCompare(y.summary))}
function timeLabel(e,d){if(e.all)return '종일';const a=sod(d);if(e.s<a)return '이어짐';return tf(e.s)+(+e.e>+e.s&&+sod(e.e)===+a?'–'+tf(e.e):'')}
const isPast=(e,now)=>e.all?e.e<=today:(+e.e===+e.s?e.s<now:e.e<now);
const dayName=d=>{const diff=Math.round((sod(d)-today)/864e5);return `${diff===0?'오늘 · ':diff===1?'내일 · ':''}${d.getMonth()+1}월 ${d.getDate()}일 (${DOW[d.getDay()]})`};
// 어느 서비스의 일정인지 보이게 하는 작은 표식(N=Notion, G=Google)과 이름표
// 구글의 공휴일 캘린더는 출처 표식을 붙이지 않는다
const isHoliday=c=>/#holiday@group\.v\.calendar\.google\.com$/i.test(c.calendarId||'');
const srcOf=c=>isHoliday(c)?'':c.accountId==='notion'||c.provider==='notion'?'notion':c.accountId==='google'||c.provider==='google'?'google':'';
const SRC={notion:['N','Notion'],google:['G','Google']};
const srcTag=c=>(SRC[srcOf(c)]||[])[1]||'';
const sb=c=>{const s=SRC[srcOf(c)];return s?`<em class="sb ${s[0].toLowerCase()}" title="${s[1]}" aria-label="${s[1]}">${s[0]}</em>`:''};
// 달력 칸에서는 색 점 대신 일정 색으로 칠한 표식을 써서 제목 자리를 아낀다
const dotOrSb=e=>{const s=SRC[srcOf(e.cal)];return s?`<em class="sb fill" title="${s[1]}" aria-label="${s[1]}">${s[0]}</em>`:'<i></i>'};
const calLabel=c=>[srcTag(c),c.name].filter(Boolean).join(' · ');
const calOpts=sel=>writable().map(c=>`<option value="${esc(c.key)}"${sel&&sel.key===c.key?' selected':''}>${esc(calLabel(c))}</option>`).join('');

function render(){
  const now=new Date(),{a,weeks}=range(),grid=F('grid');
  F('mT').textContent=`${st.month.getFullYear()}년 ${st.month.getMonth()+1}월`;
  F('stat').textContent=st.at?`${tf(new Date(st.at))} 업데이트`:(st.loading?'불러오는 중…':(st.err?'연결 안 됨':''));
  F('bRef').classList.toggle('spin',st.loading);
  const m=F('msg');
  if(st.err||st.warn){m.hidden=false;F('msgT').textContent=st.err?st.err.message:st.warn;const b=F('msgB');
    if(st.err&&NEEDS_SETUP.has(st.err.code)){b.hidden=false;b.textContent='연결 설정';b.dataset.a='setup'}
    else if(st.err&&st.err.code==='none')b.hidden=true;
    else if(st.err){b.hidden=false;b.textContent='다시 시도';b.dataset.a='retry'}
    else{b.hidden=false;b.textContent='연결 설정';b.dataset.a='setup'}}
  else m.hidden=true;
  grid.style.gridTemplateRows=`repeat(${weeks},minmax(0,1fr))`;
  grid.classList.toggle('narrow',grid.clientWidth/7<96); // 칸이 좁으면 칩 여백을 줄이고 끝을 흐리게
  const cw=grid.clientWidth/7,ch=grid.clientHeight/weeks;
  const dotMode=cw<64||ch<46,noTime=cw<120; // 칸이 낮으면 점으로 표시
  const cap=Math.max(1,Math.floor((Math.max(ch,62)-36)/22+.05));
  const di=(d,ws)=>Math.round((sod(d)-ws)/864e5);
  let h='';
  for(let w=0;w<weeks;w++){
    const ws=addDays(a,w*7),we=addDays(ws,7);
    let cells='';
    for(let c=0;c<7;c++){
      const d=addDays(ws,c),k=ymd(d),out=d.getMonth()!==st.month.getMonth(),n=onDay(d);
      const num=d.getDate()===1&&!dotMode?`${d.getMonth()+1}월 1일`:d.getDate();
      const dots=dotMode&&n.length?`<div class="dots">${n.slice(0,4).map(e=>`<i style="background:${ecol(e)}"></i>`).join('')}</div>`:'';
      cells+=`<div class="cell${out?' out':''}${+d===+today?' today':''}${d.getDay()%6===0?' wkend':''}" style="grid-column:${c+1}" data-d="${k}" role="button" tabindex="0" aria-label="${esc(dayName(d))}, 일정 ${n.length}개"><div class="dn"><span>${num}</span></div>${dots}</div>`;
    }
    let items='';
    if(!dotMode){
      // segments of this week
      const segs=st.events.filter(e=>!hidden.has(e.cal.key)&&e.s<we&&(e.e>ws||(+e.e===+e.s&&e.s>=ws))).map(e=>{
        const last=e.all?addDays(e.e,-1):(+e.e===+e.s?e.s:new Date(+e.e-1));
        const c0=Math.max(0,di(e.s,ws)),c1=Math.min(6,di(last,ws));
        const cl=sod(e.s)<ws,cr=sod(last)>=we;
        return {e,c0,c1,cl,cr,bar:e.all||c1>c0||cl||cr};
      }).sort((x,y)=>(x.c0-y.c0)||(y.bar-x.bar)||((y.c1-y.c0)-(x.c1-x.c0))||(y.e.all-x.e.all)||(x.e.s-y.e.s)||x.e.summary.localeCompare(y.e.summary));
      const lanes=[];
      for(const g of segs){let l=0;while((lanes[l]=lanes[l]||[]).some(o=>o.c0<=g.c1&&g.c0<=o.c1))l++;lanes[l].push(g);g.lane=l}
      const lim=[0,1,2,3,4,5,6].map(c=>segs.some(g=>g.lane>=cap&&g.c0<=c&&c<=g.c1)?cap-1:cap);
      const hid=[0,0,0,0,0,0,0];
      for(const g of segs){
        let run=null;
        const flush=()=>{if(!run)return;const e=g.e,d0=addDays(ws,run[0]);
          const cls=`chip${g.bar?' all seg':''}${(run[0]>g.c0||g.cl)?' cl':''}${(run[1]<g.c1||g.cr)?' cr':''}${isPast(e,now)?' past':''}${e.done?' done':''}`;
          items+=`<button class="${cls}" style="--c:${ecol(e)};grid-column:${run[0]+1}/span ${run[1]-run[0]+1};grid-row:${g.lane+2}" data-id="${esc(e.cal.key+'/'+e.id)}" data-d="${ymd(d0)}" title="${esc(e.summary+' · '+(g.bar&&!e.all?tf(e.s)+' 시작':timeLabel(e,d0)))}">${g.bar?sb(e.cal):dotOrSb(e)}<span class="t">${esc(e.summary)}</span>${g.bar||noTime?'':`<span class="h">${esc(tf(e.s))}</span>`}</button>`;run=null};
        for(let c=g.c0;c<=g.c1;c++){
          if(g.lane<lim[c]){if(run)run[1]=c;else run=[c,c]}
          else{hid[c]++;flush()}
        }
        flush();
      }
      for(let c=0;c<7;c++)if(hid[c])items+=`<button class="more" style="grid-column:${c+1};grid-row:${lim[c]+2}" data-more="${ymd(addDays(ws,c))}">${hid[c]}개 더</button>`;
    }
    h+=`<div class="wkr" style="grid-template-rows:28px repeat(${cap},20px) minmax(0,1fr)">${cells}${items}</div>`;
  }
  grid.innerHTML=h;
  if(!F('ovD').hidden)renderDay();
}
new ResizeObserver(()=>{cancelAnimationFrame(render.raf);render.raf=requestAnimationFrame(render)}).observe(F('grid'));

// ---------- 완료 체크 · 끌어서 옮기기 ----------
// 화면을 먼저 바꾸고 저장한다. 실패하면 원래대로 돌린다.
async function quickUpdate(ev,patch,update,okMsg){
  if(busy)return;
  const key=ev.cal.key+'/'+ev.id,old={};for(const k in patch)old[k]=ev[k];
  Object.assign(ev,patch);pending.set(key,{...pending.get(key),...patch});render();
  const ok=await write(T_UPD,{timeZone:TZ,updates:[{updateType:'UPDATE',event:{calendar:{accountId:ev.cal.accountId,calendarId:ev.cal.calendarId},eventId:ev.id,eventSummary:ev.summary},update}]},okMsg,false);
  if(!ok){pending.delete(key);const cur=find(key);if(cur)Object.assign(cur,old);render()}
}
function toggleDone(id){const e=find(id);if(!e||e.done===null||e.cal.ro)return;const done=!e.done;quickUpdate(e,{done},{done},done?'완료했어요.':'완료를 취소했어요.')}
function moveEvent(ev,days){
  const s=addDays(ev.s,days),e=addDays(ev.e,days),iso=d=>`${ymd(d)}T${hm(d)}:00`;
  const period=ev.all?{type:'DATE',start:{date:ymd(s)},end:{date:ymd(e)}}:{type:'DATE_TIME',start:{dateTime:iso(s),timeZone:TZ},end:{dateTime:iso(e),timeZone:TZ}};
  quickUpdate(ev,{s,e},{period},`${s.getMonth()+1}/${s.getDate()}(으)로 옮겼어요.`);
}
let drag=null,dragClick=false;
const cellAt=(x,y)=>document.elementsFromPoint(x,y).find(n=>n.classList&&n.classList.contains('cell'))||null;
function endDrag(){if(!drag)return;if(drag.ghost)drag.ghost.remove();for(const n of document.querySelectorAll('.cell.drop'))n.classList.remove('drop');document.body.classList.remove('dragging');drag=null}
F('grid').addEventListener('pointerdown',e=>{
  dragClick=false;const c=e.target.closest('.chip');if(!c||e.button!==0)return;
  const ev=find(c.dataset.id),cell=cellAt(e.clientX,e.clientY);if(!ev||!cell)return;
  drag={ev,from:cell.dataset.d,x:e.clientX,y:e.clientY,ghost:null,to:null};
});
document.addEventListener('pointermove',e=>{
  if(!drag)return;
  if(!(e.buttons&1)){endDrag();return}
  if(!drag.ghost){
    if(Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<6)return;
    dragClick=true;
    if(drag.ev.cal.ro||drag.ev.rec){toast(drag.ev.cal.ro?'읽기 전용 일정은 옮길 수 없어요.':'반복 일정은 옮길 수 없어요.');drag=null;return}
    const g=document.createElement('div');g.className='ghost-chip';g.textContent=drag.ev.summary;g.style.setProperty('--c',ecol(drag.ev));document.body.appendChild(g);drag.ghost=g;document.body.classList.add('dragging');
  }
  drag.ghost.style.left=Math.min(e.clientX+10,innerWidth-drag.ghost.offsetWidth-4)+'px';drag.ghost.style.top=(e.clientY+8)+'px';
  const cell=cellAt(e.clientX,e.clientY);drag.to=cell?cell.dataset.d:null;
  for(const n of document.querySelectorAll('.cell.drop'))n.classList.remove('drop');
  if(cell)cell.classList.add('drop');
});
document.addEventListener('pointerup',()=>{
  if(!drag)return;const {ev,from,to,ghost}=drag;endDrag();
  if(!ghost||!to||to===from)return;
  const days=Math.round((parseYmd(to)-parseYmd(from))/864e5),now=find(ev.cal.key+'/'+ev.id);if(now&&days)moveEvent(now,days);
});
document.addEventListener('pointercancel',endDrag);
F('grid').addEventListener('contextmenu',e=>{const c=e.target.closest('.chip');if(c)toggleDone(c.dataset.id)});

// ---------- 일정 알림 ----------
// 화면에 보이는 달과 상관없이, 오늘부터 이틀치 일정을 따로 읽어 둔다.
const LEADS=[['off','끄기'],['0','시작할 때'],['5','5분 전'],['10','10분 전'],['30','30분 전'],['60','1시간 전']];
const lead=()=>{const v=String(store.get('notify','10'));return LEADS.some(l=>l[0]===v)?v:'10'};
let soon=[],soonAt=0;
async function loadSoon(){
  soonAt=Date.now();
  try{const p=await invoke('cal_list',{timeMin:isoLocal(sod(new Date())),timeMax:isoLocal(addDays(sod(new Date()),2))});
    const out=[];for(const a of p.accounts||[])for(const c of a.calendars||[]){const cal={key:a.accountId+'|'+c.calendarId,name:c.name||''};for(const e of c.events||[])out.push(norm(e,cal))}soon=out}catch(e){}
}
async function checkNotify(){
  const v=lead();if(!TAURI||v==='off')return;
  if(Date.now()-soonAt>=300000)await loadSoon();
  const now=Date.now(),before=+v*60000,sent=store.get('notified',{});let changed=false;
  for(const k in sent)if(sent[k]<now-864e5){delete sent[k];changed=true}
  for(const e of soon){
    if(e.all||e.done||hidden.has(e.cal.key))continue;
    const at=+e.s,k=e.cal.key+'/'+e.id+'@'+at;
    if(sent[k]||now<at-before||now>at+300000)continue;
    sent[k]=at;changed=true;
    const min=Math.round((at-now)/60000);
    invoke('notify',{title:e.summary,body:`${tf(e.s)} · ${min>0?min+'분 뒤 시작':'지금 시작'} · ${calLabel(e.cal)}`}).catch(()=>{});
  }
  if(changed)store.set('notified',sent);
}

// ---------- 오늘·이번 주 목록 ----------
let listTab=store.get('listTab','today'),listLive=null,listReq=0;
function listRange(){const t=sod(new Date());return listTab==='today'?[t,addDays(t,1)]:[addDays(t,-t.getDay()),addDays(t,7-t.getDay())]}
function listEvents(src){
  const [a,b]=listRange();
  return src.filter(e=>!hidden.has(e.cal.key)&&(e.e>e.s?(e.s<b&&e.e>a):(e.s>=a&&e.s<b)));
}
function renderList(){
  const [a,b]=listRange(),src=listLive||st.events,evs=listEvents(src),now=new Date(),box=F('lList'),t=sod(now);
  for(const x of document.querySelectorAll('#lTabs button'))x.setAttribute('aria-selected',String(x.dataset.t===listTab));
  F('lSub').textContent=listTab==='today'?`${a.getMonth()+1}월 ${a.getDate()}일 (${DOW[a.getDay()]})`:`${a.getMonth()+1}월 ${a.getDate()}일 – ${addDays(b,-1).getMonth()+1}월 ${addDays(b,-1).getDate()}일`;
  const days=[];for(let d=a;d<b;d=addDays(d,1))days.push(d);
  const line=(e,i,d)=>{
    const sub=[e.loc,e.cal.name].filter(Boolean).join(' · '),past=!e.all&&e.e<=now&&+d===+t;
    const first=e.all||(e.s<d),tm=first?['종일','']:[tf(e.s).replace(/^(오전|오후) /,''),e.s.getHours()<12?'오전':'오후'];
    const dim=e.done||past;
    return `<button type="button" class="qr${dim?' done':''}" style="--c:${ecol(e)}" data-i="${i}"><span class="qd tm"><b>${esc(tm[0])}</b>${tm[1]?`<small>${tm[1]}</small>`:''}</span><span class="qm"><span class="qt">${sb(e.cal)}${esc(e.summary)}</span>${sub?`<small>${esc(sub)}</small>`:''}</span><span class="qh">${e.done?'완료':(!e.all&&e.e>e.s&&e.e.toDateString()===e.s.toDateString()?'~ '+esc(tf(e.e)):'')}</span></button>`};
  const flat=[];let html='';
  for(const d of days){
    const day=evs.filter(e=>e.e>e.s?(e.s<addDays(d,1)&&e.e>d):(e.s>=d&&e.s<addDays(d,1))).sort((x,y)=>(y.all-x.all)||(x.s-y.s));
    if(listTab==='week'||true){
      const n=Math.round((d-t)/864e5),nm=n===0?'오늘':n===1?'내일':`${DOW[d.getDay()]}요일`;
      if(listTab==='today'&&!day.length)continue;
      if(listTab==='week')html+=`<div class="qg${n===0?' now':''}">${nm} <span>${d.getMonth()+1}월 ${d.getDate()}일</span></div>`;
      if(listTab==='week'&&!day.length){html+='<div class="qn">일정 없음</div>';continue}
    }
    for(const e of day){html+=line(e,flat.length,d);flat.push(e)}
  }
  listFlat=flat;
  box.innerHTML=flat.length||listTab==='week'?html:'<div class="none">오늘은 일정이 없어요.</div>';
}
let listFlat=[];
async function openList(){
  for(const id of ['ovD','ovS','ovT','ovC','ovF'])F(id).hidden=true;
  listLive=null;F('ovL').hidden=false;renderList();
  if(!TAURI)return;
  const mine=++listReq;
  try{
    const [a,b]=[addDays(sod(new Date()),-7),addDays(sod(new Date()),15)],p=await invoke('cal_list',{timeMin:isoLocal(a),timeMax:isoLocal(b)});
    if(mine!==listReq||F('ovL').hidden)return;
    const out=[];
    for(const ac of p.accounts||[])for(const c of ac.calendars||[]){const key=ac.accountId+'|'+c.calendarId,cal=st.cals.find(x=>x.key===key)||calOf(ac,c,PAL[0]);for(const e of c.events||[])out.push(norm(e,cal))}
    listLive=out;renderList();
  }catch(err){}
}
F('bList').addEventListener('click',openList);
F('lTabs').addEventListener('click',e=>{const b=e.target.closest('button');if(!b)return;listTab=b.dataset.t;store.set('listTab',listTab);renderList()});
F('lList').addEventListener('click',e=>{const b=e.target.closest('.qr');if(!b)return;const ev=listFlat[+b.dataset.i];if(!ev)return;F('ovL').hidden=true;st.month=som(ev.s);st.sel=ymd(ev.s);watch();openSheet(ev)});
F('lClose').addEventListener('click',()=>F('ovL').hidden=true);
F('ovL').addEventListener('click',e=>{if(e.target===F('ovL'))F('ovL').hidden=true});

// ---------- 일정 검색 ----------
// 화면의 달과 상관없이 앞뒤 1년을 읽어서 제목·장소·메모에서 찾는다.
let found=null,finding=0;
async function openSearch(){
  if(!TAURI){toast('설치한 앱에서만 검색할 수 있어요.');return}
  for(const id of ['ovD','ovS','ovT','ovC','ovL'])F(id).hidden=true;
  F('ovF').hidden=false;F('qIn').value='';found=null;renderSearch();F('qIn').focus();
  const mine=++finding;
  try{
    const t=sod(new Date()),p=await invoke('cal_list',{timeMin:isoLocal(addDays(t,-365)),timeMax:isoLocal(addDays(t,366))});
    if(mine!==finding)return;
    const out=[];
    for(const a of p.accounts||[])for(const c of a.calendars||[]){const key=a.accountId+'|'+c.calendarId,cal=st.cals.find(x=>x.key===key)||calOf(a,c,PAL[0]);for(const e of c.events||[])out.push(norm(e,cal))}
    found={list:out,warn:p.warn||''};
  }catch(err){if(mine!==finding)return;found={list:[],warn:(err&&err.message)||'일정을 읽지 못했어요.'}}
  renderSearch();
}
function hits(){
  const q=F('qIn').value.trim().toLowerCase();if(!q||!found)return [];
  const now=sod(new Date());
  return found.list.filter(e=>!hidden.has(e.cal.key)&&[e.summary,e.loc,e.desc].some(v=>v&&v.toLowerCase().includes(q)))
    .sort((a,b)=>{const pa=a.e<=now,pb=b.e<=now;return pa!==pb?(pa?1:-1):(pa?b.s-a.s:a.s-b.s)});
}
function renderSearch(){
  const q=F('qIn').value.trim(),h=hits(),box=F('qList');
  F('qWarn').textContent=found&&found.warn&&found.warn!==MSG.not_configured?found.warn:'';
  if(!found){box.innerHTML='<div class="none">일정을 읽는 중…</div>';return}
  if(!q){box.innerHTML='';return}
  if(!h.length){box.innerHTML='<div class="none">찾는 일정이 없어요.</div>';return}
  const mark=t=>{const x=esc(t),k=esc(q),i=x.toLowerCase().indexOf(k.toLowerCase());return i<0?x:x.slice(0,i)+'<mark>'+x.slice(i,i+k.length)+'</mark>'+x.slice(i+k.length)};
  const now=sod(new Date()),yr=now.getFullYear();
  const row=(e,i)=>{const sub=[DOW[e.s.getDay()]+'요일',e.loc,e.cal.name].filter(Boolean).join(' · ');
    return `<button type="button" class="qr${e.done?' done':''}" style="--c:${ecol(e)}" data-i="${i}"><span class="qd"><b>${e.s.getDate()}</b><small>${e.s.getFullYear()!==yr?e.s.getFullYear()+'.':''}${e.s.getMonth()+1}월</small></span><span class="qm"><span class="qt">${sb(e.cal)}${mark(e.summary)}</span><small>${mark(sub)}</small></span><span class="qh">${esc(e.all?'종일':tf(e.s))}</span></button>`};
  const shown=h.slice(0,100);let html='',last='';
  shown.forEach((e,i)=>{const g=e.e<=now?'지난 일정':'다가오는 일정';if(g!==last){html+=`<div class="qg">${g}</div>`;last=g}html+=row(e,i)});
  box.innerHTML=html+(h.length>100?`<div class="none">${h.length}개 중 100개만 보여요. 검색어를 더 넣어 주세요.</div>`:'');
}
function pickHit(i){const e=hits()[i];if(!e)return;F('ovF').hidden=true;st.month=som(e.s);st.sel=ymd(e.s);watch();openSheet(e)}
F('qIn').addEventListener('input',renderSearch);
F('qIn').addEventListener('keydown',e=>{if(e.key==='Enter'&&!e.isComposing){e.preventDefault();pickHit(0)}});
F('qList').addEventListener('click',e=>{const b=e.target.closest('.qr');if(b)pickHit(+b.dataset.i)});
F('qClose').addEventListener('click',()=>F('ovF').hidden=true);
F('ovF').addEventListener('click',e=>{if(e.target===F('ovF'))F('ovF').hidden=true});
F('bFind').addEventListener('click',openSearch);
document.addEventListener('keydown',e=>{if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='f'){e.preventDefault();if(F('ovE').hidden)openSearch()}});

// ---------- day sheet ----------
function renderDay(){
  const d=parseYmd(st.sel),ev=onDay(d),now=new Date();
  F('dT').textContent=dayName(d);
  F('dList').innerHTML=ev.length?ev.map(e=>`<div class="drow${e.done?' done':''}">${e.done===null||e.cal.ro?'':`<button class="chk" role="checkbox" aria-checked="${e.done}" aria-label="${esc(e.summary)} 완료" data-done="${esc(e.cal.key+'/'+e.id)}" style="--c:${ecol(e)}"></button>`}<button class="row" style="--c:${ecol(e)}" data-id="${esc(e.cal.key+'/'+e.id)}"><i></i><span>${sb(e.cal)}${esc(e.summary)}<small>${esc(e.cal.name)}${e.rec?' · 반복':''}</small></span><span class="h"${isPast(e,now)?' style="opacity:.6"':''}>${esc(timeLabel(e,d))}</span></button></div>`).join(''):`<div class="none">${st.loading&&!st.at?'불러오는 중…':'일정 없음'}</div>`;
  const w=writable();
  F('dCal').innerHTML=w.length?calOpts(defCal()):'<option>캘린더 없음</option>';
  const lock=!w.length||!mcp;F('dIn').readOnly=lock;F('dIn').classList.toggle('locked',lock);F('dIn').value=lock?'':F('dIn').value;F('dIn').placeholder=lock?'먼저 캘린더를 연결해 주세요':'이 날에 할 일 추가 (Enter)';F('dIn').setAttribute('aria-label',F('dIn').placeholder);F('dCal').disabled=lock;
}
function openDay(k){st.sel=k;render();renderDay();F('ovD').hidden=false;setTimeout(()=>F('dIn').readOnly?F('dClose').focus():F('dIn').focus(),0)}
F('dClose').addEventListener('click',()=>F('ovD').hidden=true);
F('ovD').addEventListener('click',e=>{if(e.target===F('ovD'))F('ovD').hidden=true});
F('dList').addEventListener('click',e=>{const k=e.target.closest('.chk');if(k){toggleDone(k.dataset.done);return}const b=e.target.closest('.row');if(!b)return;const ev=find(b.dataset.id);if(ev){F('ovD').hidden=true;openSheet(ev)}});
F('dAdd').addEventListener('click',()=>{F('ovD').hidden=true;openSheet(null)});
F('dCal').addEventListener('change',e=>store.set('defCal',e.target.value));
F('dIn').addEventListener('click',()=>{if(F('dIn').readOnly&&window.__TAURI__){F('ovD').hidden=true;openConnect()}});
F('dQuick').addEventListener('submit',async e=>{e.preventDefault();const t=F('dIn').value.trim();if(!t||busy)return;
  const cal=st.cals.find(c=>c.key===F('dCal').value);if(!cal)return;
  const d=parseYmd(st.sel);F('dIn').value='';
  const ok=await write(T_NEW,{timeZone:TZ,events:[{summary:t,period:{type:'DATE',start:{date:st.sel},end:{date:ymd(addDays(d,1))}},calendar:{accountId:cal.accountId,calendarId:cal.calendarId}}]},`${d.getMonth()+1}/${d.getDate()}에 추가했어요.`,false);
  if(!ok)F('dIn').value=t;else F('dIn').focus()});

// ---------- edit sheet ----------
const find=id=>st.events.find(x=>x.cal.key+'/'+x.id===id);
function note(t){F('fNote').textContent=t||''}
function syncAll(){const a=F('fAll').checked;F('lSt').hidden=a;F('lEt').hidden=a}
function openSheet(ev){
  cur=ev||null;note('');F('fConf').hidden=true;
  const ro=!!ev&&(ev.cal.ro||ev.rec);
  F('fT').textContent=ev?(ro?'일정 보기':'일정 수정'):'새 일정';
  let s,e,all;
  if(ev){s=ev.s;e=ev.e;all=ev.all}
  else{const d=parseYmd(st.sel),n=new Date();s=new Date(d.getFullYear(),d.getMonth(),d.getDate(),Math.min(n.getHours()+1,23),0);e=new Date(+s+36e5);all=false}
  F('fSum').value=ev?ev.summary:'';F('fAll').checked=all;
  F('fSd').value=ymd(s);F('fSt').value=hm(s);F('fEd').value=ymd(all?addDays(e,-1):e);F('fEt').value=hm(e);syncAll();
  F('lCal').hidden=!!ev;F('fCalRo').hidden=!ev;
  colorState=undefined;
  if(ev)F('fCalRo').textContent='캘린더: '+calLabel(ev.cal)+(ev.cal.email?' ('+ev.cal.email+')':'');
  else F('fCal').innerHTML=writable().map(c=>`<option value="${esc(c.key)}"${defCal()&&defCal().key===c.key?' selected':''}>${esc(calLabel(c))}${c.email?' · '+esc(c.email):''}</option>`).join('');
  F('fLoc').value=ev&&ev.loc||'';
  F('fDesc').value=ev&&ev.desc||'';
  let info='';
  if(ev&&ev.cal.ro)info='읽기 전용 캘린더라 일정은 바꿀 수 없어요. 색은 고르는 즉시 이 PC에만 저장돼요(다른 기기에는 안 보여요).';
  else if(ev&&ev.rec)info='반복 일정은 실수로 전체가 바뀌지 않도록 '+(ev.cal.provider==='google'?'Google 캘린더':'Notion')+'에서 열어 수정해 주세요. 색은 여기서 고르면 모든 날짜에 바로 적용돼요.';
  else if(ev&&ev.meet)info='참석자가 있는 일정이라 바꾸면 참석자에게 알림이 갈 수 있어요.';
  else if(ev&&!ev.cal.sync&&srcOf(ev.cal)==='notion')info='이 데이터베이스는 일정 색이 이 PC에만 저장돼요. 연결 설정에서 “색 동기화 켜기”를 누르면 다른 기기에서도 같은 색이 보여요.';
  F('fInfo').textContent=info;F('fInfo').hidden=!info;
  for(const id of ['fSum','fAll','fSd','fSt','fEd','fEt','fLoc','fDesc'])F(id).disabled=ro;
  sheetRo=ro;
  tpAll();
  F('fSave').hidden=ro;F('fDel').hidden=!ev||ro;
  F('fOpen').hidden=!(ev&&ev.url);F('fOpen').textContent=ev&&ev.cal.provider==='google'?'Google 캘린더에서 열기':'Notion에서 열기';if(ev&&ev.url)F('fOpen').href=ev.url;
  syncExtra();paintColor();
  sheetPeriod=ev?JSON.stringify((buildPeriod()||{}).p||null):'';
  F('lDone').hidden=!ev||ev.done===null;F('fDone').checked=!!(ev&&ev.done);F('fDone').disabled=ro;
  F('lRep').hidden=!!ev;F('fRep').value='';F('fCnt').value=10;syncRepeat();
  F('ovE').hidden=false;
  setTimeout(()=>(ro?F('fCancel'):F('fSum')).focus(),0);
}
// 장소·메모 칸은 그 캘린더가 저장할 수 있을 때만 보여 준다 (입력한 값이 버려지지 않게)
// 일정 색: undefined=건드리지 않음, '#rrggbb'=고른 색, null=캘린더 색으로 되돌림
let colorState;
function paintColor(){
  const c=cur?cur.cal:sheetCal();const hex=colorState===undefined?(cur?ecol(cur):(c?c.color:PAL[1])):(colorState||(c?c.color:PAL[1]));
  F('fColor').value=hex;
  F('fSw').querySelectorAll('button').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.c.toLowerCase()===hex.toLowerCase())));
  F('fColor').classList.toggle('cust',!PAL.some(c=>c.toLowerCase()===hex.toLowerCase()));
  F('fColorReset').hidden=!(colorState||(colorState===undefined&&cur&&ownCol(cur)));
  F('fColorHint').textContent=c&&c.sync?'색은 일정에 저장돼서 다른 기기에서도 같은 색으로 보여요.':'색은 이 PC에만 저장돼요. 다른 기기에서는 캘린더 색으로 보여요.';
}
let sheetRo=false,sheetPeriod='';
// 잠긴 일정(읽기 전용·반복)은 저장 버튼이 없으므로 색을 고르는 즉시 저장한다
function pickColorFor(hex){colorState=hex;if(sheetRo&&cur){commitColor(cur,hex);colorState=undefined}paintColor()}
function syncExtra(){const c=cur?cur.cal:st.cals.find(x=>x.key===F('fCal').value);F('lLoc').hidden=!!(c&&c.noLoc);F('lDesc').hidden=!!(c&&c.noDesc)}
const REPEAT={DAILY:['DAILY',1],WEEKLY:['WEEKLY',1],BIWEEKLY:['WEEKLY',2],MONTHLY:['MONTHLY',1],YEARLY:['YEARLY',1]};
const sheetCal=()=>st.cals.find(x=>x.key===F('fCal').value);
const repeatMax=c=>c&&c.provider==='notion'?52:365;
function syncRepeat(){
  const c=sheetCal(),on=!F('lRep').hidden&&!!F('fRep').value,notion=!!c&&c.provider==='notion';
  F('lCnt').hidden=!on;F('fCnt').disabled=!on; // 숨은 칸의 값 때문에 저장이 막히지 않게
  F('fRepNote').hidden=!on;F('fRepNote').textContent=notion?'Notion에는 반복 기능이 없어서 일정을 하나씩 따로 만들어요. 나중에 고치거나 지울 때도 하나씩이에요. (최대 52개)':'Google 반복 일정으로 만들어요. 위젯에서는 고치거나 지울 수 없고 Google 캘린더에서 해야 해요.';
}
// 반복할 때마다의 기간. 없는 날짜(31일, 2월 29일)는 Google처럼 건너뛴다.
function occurrences(p,rule,n){
  const [freq,step]=REPEAT[rule],timed=p.type==='DATE_TIME';
  const sd=parseYmd((timed?p.start.dateTime:p.start.date).slice(0,10)),len=Math.round((parseYmd((timed?p.end.dateTime:p.end.date).slice(0,10))-sd)/864e5);
  const out=[];
  for(let k=0;out.length<n&&k<n*50;k++){
    let d;
    if(freq==='DAILY')d=addDays(sd,k*step);
    else if(freq==='WEEKLY')d=addDays(sd,k*step*7);
    else{d=new Date(sd.getFullYear()+(freq==='YEARLY'?k*step:0),sd.getMonth()+(freq==='MONTHLY'?k*step:0),sd.getDate());if(d.getDate()!==sd.getDate())continue}
    const at=(x,v)=>timed?{...v,dateTime:ymd(x)+v.dateTime.slice(10)}:{date:ymd(x)};
    out.push({type:p.type,start:at(d,p.start),end:at(addDays(d,len),p.end)});
  }
  return out;
}
function closeSheet(){F('ovE').hidden=true;cur=null}
function setBusy(b){busy=b;F('fSave').disabled=b;F('fYes').disabled=b;F('fSave').textContent=b?'저장 중…':'저장'}
function toast(t){const x=F('toast');x.textContent=t;x.hidden=false;clearTimeout(toast.t);toast.t=setTimeout(()=>x.hidden=true,2400)}
let lastRes;
async function write(tool,inp,ok,fromSheet){
  lastRes=undefined;
  if(!mcp)return false;
  setBusy(true);let good=false;
  try{lastRes=await mcp.callTool(SRV,tool,inp,{cache:false});good=true;if(fromSheet)closeSheet();toast(ok)}
  catch(err){const c=err&&err.code;let t;
    if(c==='offline')t='응답을 받지 못했어요. 반영됐을 수도 있으니 달력에서 확인한 뒤 다시 시도해 주세요.';
    else t=MSG[c]||(err&&err.message)||(typeof err==='string'?err:'')||'저장하지 못했어요.';
    if(fromSheet)note(t);else toast(t);}
  finally{setBusy(false);refresh()}
  return good;
}
function buildPeriod(){
  const sd=F('fSd').value,ed=F('fEd').value||sd;
  if(!sd)return {err:'시작 날짜를 골라 주세요.'};
  if(F('fAll').checked){if(ed<sd)return {err:'종료 날짜가 시작 날짜보다 빨라요.'};return {p:{type:'DATE',start:{date:sd},end:{date:ymd(addDays(parseYmd(ed),1))}}}}
  const s=`${sd}T${F('fSt').value||'09:00'}:00`,e=`${ed}T${F('fEt').value||F('fSt').value||'10:00'}:00`;
  if(e<s)return {err:'종료 시간이 시작 시간보다 빨라요.'};
  return {p:{type:'DATE_TIME',start:{dateTime:s,timeZone:TZ},end:{dateTime:e,timeZone:TZ}}};
}
F('fE').addEventListener('submit',async ev=>{
  ev.preventDefault();if(busy)return;
  const sum=F('fSum').value.trim();if(!sum){note('제목을 입력해 주세요.');return}
  const pr=buildPeriod();if(pr.err){note(pr.err);return}
  note('');
  if(cur){
    // 바뀐 게 색뿐이면 색만 저장한다 (일정 내용 저장 요청은 보내지 않음)
    const same=sum===cur.summary&&JSON.stringify(pr.p)===sheetPeriod
      &&(F('lLoc').hidden||F('fLoc').value===(cur.loc||''))&&(F('lDesc').hidden||F('fDesc').value===(cur.desc||''))
      &&(F('lDone').hidden||F('fDone').checked===cur.done);
    if(same){const t=cur,cs=colorState;closeSheet();if(cs!==undefined){commitColor(t,cs);toast('색을 바꿨어요.')}return}
    const up={summary:sum,period:pr.p};
    if(!F('lLoc').hidden&&F('fLoc').value!==(cur.loc||''))up.location=F('fLoc').value;
    if(!F('lDesc').hidden&&F('fDesc').value!==(cur.desc||''))up.description=F('fDesc').value;
    if(!F('lDone').hidden&&F('fDone').checked!==cur.done)up.done=F('fDone').checked;
    const target=cur,cs=colorState;
    const okU=await write(T_UPD,{timeZone:TZ,updates:[{updateType:'UPDATE',event:{calendar:{accountId:target.cal.accountId,calendarId:target.cal.calendarId},eventId:target.id,eventSummary:target.summary},update:up}]},'저장했어요.',true);
    if(okU&&cs!==undefined)commitColor(target,cs);
  }else{
    const cal=st.cals.find(c=>c.key===F('fCal').value);if(!cal){note('캘린더를 골라 주세요.');return}
    const e={summary:sum,period:pr.p,calendar:{accountId:cal.accountId,calendarId:cal.calendarId}};
    if(!F('lLoc').hidden&&F('fLoc').value.trim())e.location=F('fLoc').value.trim();
    if(!F('lDesc').hidden&&F('fDesc').value.trim())e.description=F('fDesc').value.trim();
    store.set('defCal',cal.key);
    let events=[e],done='추가했어요.';
    const rule=F('fRep').value;
    if(rule){
      const n=Math.floor(+F('fCnt').value),max=repeatMax(cal);
      if(!(n>=2&&n<=max)){note(`반복 횟수는 2에서 ${max} 사이로 넣어 주세요.`);return}
      if(cal.provider==='notion'){events=occurrences(pr.p,rule,n).map(period=>({...e,period}));done=`${n}개 추가했어요.`}
      else{const [freq,step]=REPEAT[rule];e.recurrence=[`RRULE:FREQ=${freq};INTERVAL=${step};COUNT=${n}`];done='반복 일정을 추가했어요.'}
    }
    const cs=colorState;
    // 색을 저장할 수 있는 캘린더면 만들 때 색도 같이 보낸다
    if(cs&&cal.sync)events=events.map(x=>({...x,color:cs}));
    const okN=await write(T_NEW,{timeZone:TZ,events},done,true);
    if(okN&&cs&&!cal.sync&&Array.isArray(lastRes)){for(const id of lastRes)if(id)evColors[cal.key+'/'+id]=cs;saveColors();render()}
  }
});
F('fAll').addEventListener('change',()=>{
  // 종일을 풀었는데 시작·끝이 같은 날 0:00이면, 다음 정시부터 한 시간으로 채운다.
  if(!F('fAll').checked&&F('fSd').value===F('fEd').value&&F('fSt').value===F('fEt').value){
    const h=Math.min(new Date().getHours()+1,23);
    F('fSt').value=`${pad(h)}:00`;F('fEt').value=h<23?`${pad(h+1)}:00`:'23:59';tpAll();
  }
  syncAll();
});
F('fCal').addEventListener('change',()=>{syncExtra();syncRepeat();paintColor()});
F('fSw').innerHTML=PAL.map((c,i)=>`<button type="button" class="swb" data-c="${c}" style="background:${c}" aria-label="${PAL_NAME[i]}" title="${PAL_NAME[i]}" aria-pressed="false"></button>`).join('');
F('fSw').addEventListener('click',e=>{const b=e.target.closest('.swb');if(b&&!b.disabled)pickColorFor(b.dataset.c)});
F('fColor').addEventListener('input',()=>pickColorFor(F('fColor').value));
F('fColorReset').addEventListener('click',()=>pickColorFor(null));
F('fRep').addEventListener('change',syncRepeat);
F('fSd').addEventListener('change',()=>{if(F('fEd').value<F('fSd').value)F('fEd').value=F('fSd').value});
F('fCancel').addEventListener('click',closeSheet);
F('fDel').addEventListener('click',()=>{F('fConf').hidden=false;F('fYes').focus()});
F('fNo').addEventListener('click',()=>{F('fConf').hidden=true});
F('fYes').addEventListener('click',async()=>{if(!cur||busy)return;
  const gone=cur;
  if(await write(T_DEL,{events:[{calendar:{accountId:gone.cal.accountId,calendarId:gone.cal.calendarId},eventId:gone.id,eventSummary:gone.summary}]},'삭제했어요.',true)&&(evColors[evKey(gone)]||colorQ[evKey(gone)])){delete evColors[evKey(gone)];delete colorQ[evKey(gone)];saveColors()}});
F('ovE').addEventListener('click',e=>{if(e.target===F('ovE')&&!busy)closeSheet()});

// ---------- grid & header ----------
const RM=matchMedia('(prefers-reduced-motion: reduce)');
const EASE='cubic-bezier(.16,1,.3,1)'; // 빠르게 출발해서 부드럽게 멈추는 곡선
// 달 넘김: 이전 달 화면을 복제해 밀어내고, 새 달을 반대쪽에서 밀어 넣는다 (axis: 'x'=버튼·방향키, 'y'=휠)
function snapGrid(){
  const g=F('grid'),cal=F('cal');
  for(const x of cal.querySelectorAll('.gx'))x.remove();
  if(RM.matches||!g.animate||!g.clientWidth)return null;
  const cs=getComputedStyle(g),c=g.cloneNode(true);
  c.removeAttribute('id');c.classList.add('gx');c.setAttribute('aria-hidden','true');c.inert=true;
  c.style.cssText+=`;position:absolute;left:${g.offsetLeft}px;top:${g.offsetTop}px;width:${g.offsetWidth}px;height:${g.offsetHeight}px;margin:0;gap:${cs.gap};padding:${cs.padding};pointer-events:none;z-index:2`;
  cal.appendChild(c);return c;
}
function slide(n,snap,axis='x'){
  const g=F('grid');
  if(!snap||!n){if(snap)snap.remove();return}
  const dist=axis==='x'?Math.min(g.offsetWidth*.22,140):Math.min(g.offsetHeight*.16,72);
  const tr=v=>axis==='x'?`${v}px 0`:`0 ${v}px`;
  g.getAnimations().forEach(x=>x.cancel());
  const out=snap.animate([{translate:tr(0),opacity:1},{translate:tr(-n*dist),opacity:0}],{duration:200,easing:'cubic-bezier(.4,0,1,1)',fill:'forwards'});
  out.finished.then(()=>snap.remove(),()=>snap.remove());
  g.animate([{translate:tr(n*dist),opacity:0},{translate:tr(0),opacity:1}],{duration:340,easing:EASE});
}
const go=(n,axis='x')=>{const snap=snapGrid();st.month=new Date(st.month.getFullYear(),st.month.getMonth()+n,1);watch();slide(n,snap,axis)};
function goToday(){const t=som(today),n=Math.sign(t-st.month),snap=n?snapGrid():null;st.month=t;st.sel=ymd(today);watch();slide(n,snap)}

// ---------- 창(시트) 열고 닫기 모션 ----------
// 앱 곳곳에서 F(id).hidden=true/false 로 창을 여닫으므로, hidden 속성을 가로채 애니메이션을 끼워 넣는다.
// 읽을 때는 '논리적 상태'를 돌려줘서(닫는 중이면 true) 기존 코드가 그대로 동작한다.
const H=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'hidden');
const closing=new Set();
let lastPt=null;
document.addEventListener('pointerdown',e=>{lastPt={x:e.clientX,y:e.clientY,t:performance.now()}},true);
function motion(el,show,hide){
  let want=H.get.call(el),anims=[];
  const finish=()=>{anims.forEach(a=>a.cancel());anims=[];closing.delete(el);el.style.pointerEvents='';if(want)H.set.call(el,true)};
  el._finish=finish;
  Object.defineProperty(el,'hidden',{configurable:true,get:()=>want,set(v){
    v=!!v;if(v===want)return;want=v;
    anims.forEach(a=>a.cancel());anims=[];closing.delete(el);el.style.pointerEvents='';
    if(!v){H.set.call(el,false);if(!RM.matches&&el.animate)anims=show(el)||[];return}
    if(RM.matches||!el.animate||H.get.call(el)){H.set.call(el,true);return}
    anims=hide(el)||[];closing.add(el);el.style.pointerEvents='none';
    Promise.all(anims.map(a=>a.finished)).then(()=>{if(want)finish()},()=>{});
  }});
}
for(const ov of document.querySelectorAll('.ov'))motion(ov,ov=>{
  const sh=ov.firstElementChild,swap=[...closing].some(x=>x.classList.contains('ov'));
  // 다른 창에서 넘어올 때는 배경을 다시 어둡게 하지 않고 바로 바꿔 깜빡임을 없앤다
  for(const x of [...closing])if(x.classList.contains('ov'))x._finish();
  const r=sh.getBoundingClientRect();
  if(lastPt&&performance.now()-lastPt.t<600){
    const ox=Math.max(0,Math.min(r.width,lastPt.x-r.left)),oy=Math.max(0,Math.min(r.height,lastPt.y-r.top));
    sh.style.transformOrigin=`${ox}px ${oy}px`;
  }else sh.style.transformOrigin='';
  const a=[sh.animate([{opacity:0,scale:.97,translate:'0 4px'},{opacity:1,scale:1,translate:'0 0'}],{duration:swap?160:220,easing:EASE})];
  if(!swap)a.push(ov.animate([{backgroundColor:'rgb(15 15 15/0)'},{}],{duration:220,easing:'ease-out'}));
  return a;
},ov=>{
  const sh=ov.firstElementChild;sh.style.transformOrigin='';
  return [sh.animate([{opacity:1,scale:1},{opacity:0,scale:.96}],{duration:150,easing:'cubic-bezier(.4,0,1,1)',fill:'forwards'}),
    ov.animate([{},{backgroundColor:'rgb(15 15 15/0)'}],{duration:180,easing:'ease-in',fill:'forwards'})];
});
motion(F('toast'),t=>[t.animate([{opacity:0,translate:'0 14px',scale:.96},{opacity:1,translate:'0 0',scale:1}],{duration:280,easing:EASE})],
  t=>[t.animate([{opacity:1},{opacity:0,translate:'0 6px'}],{duration:180,easing:'ease-in',fill:'forwards'})]);
// mouse wheel / trackpad: one month per notch, accumulated so a fast flick doesn't skip months
let wAcc=0,wLock=0,wIdle=0;
F('cal').addEventListener('wheel',e=>{
  if(e.ctrlKey)return;
  const d=Math.abs(e.deltaY)>=Math.abs(e.deltaX)?e.deltaY:e.deltaX;if(!d)return;
  e.preventDefault();
  const px=d*(e.deltaMode===1?16:e.deltaMode===2?400:1),now=Date.now();
  clearTimeout(wIdle);wIdle=setTimeout(()=>{wAcc=0},180);
  if(now<wLock){wAcc=0;return}
  wAcc+=px;
  if(Math.abs(wAcc)>=50){const n=wAcc>0?1:-1;wAcc=0;wLock=now+320;go(n,'y')}
},{passive:false});
F('grid').addEventListener('click',e=>{
  if(dragClick){dragClick=false;return}
  const c=e.target.closest('.chip');if(c){const ev=find(c.dataset.id);if(ev){st.sel=c.dataset.d||ymd(ev.s);openSheet(ev)}return}
  const m=e.target.closest('.more');if(m){openDay(m.dataset.more);return}
  const cell=e.target.closest('.cell');if(cell)openDay(cell.dataset.d);
});
F('grid').addEventListener('keydown',e=>{if((e.key==='Enter'||e.key===' ')&&e.target.classList.contains('cell')){e.preventDefault();openDay(e.target.dataset.d)}});
F('prev').addEventListener('click',()=>go(-1));
F('next').addEventListener('click',()=>go(1));
F('bToday').addEventListener('click',goToday);
F('bRef').addEventListener('click',refresh);
F('bAdd').addEventListener('click',()=>{if(!writable().length){toast('쓸 수 있는 캘린더를 아직 불러오지 못했어요.');return}openSheet(null)});
F('msgB').addEventListener('click',async e=>{
  if(e.currentTarget.dataset.a==='setup')openConnect();
  else refresh()});
document.addEventListener('keydown',e=>{
  const open=['ovE','ovF','ovL','ovU','ovC','ovD','ovS','ovT'].find(id=>!F(id).hidden);
  if(e.key==='Escape'&&open){if(open==='ovE'&&busy)return;open==='ovE'?closeSheet():F(open).hidden=true;return}
  if(open||/INPUT|SELECT|TEXTAREA/.test(document.activeElement.tagName))return;
  if(e.key==='ArrowLeft'||e.key==='PageUp')go(-1);
  else if(e.key==='ArrowRight'||e.key==='PageDown')go(1);
});

// ---------- settings ----------
function renderSettings(){
  const groups={};for(const c of st.cals){const g=c.provider==='notion'?'Notion':(c.provider==='google'?'Google · ':'')+c.email;(groups[g]=groups[g]||[]).push(c)}
  let h='<p class="info">시간 표시</p>'+[['12','12시간','오전 9:00'],['24','24시간','24:00']].map(([v,l,x])=>`<label class="ck"><input type="radio" name="clock" value="${v}"${curClock===v?' checked':''}> ${l} <small>${x}</small></label>`).join('')
    +'<hr><p class="info">캘린더 연동</p>';
  if(!st.cals.length)h+='<p class="info">캘린더를 불러오면 여기에 나와요.</p>';
  for(const g in groups)h+=`<div class="grp">${esc(g)}</div>`+groups[g].map(c=>`<div class="crow"><label class="ck"><input type="checkbox" data-k="${esc(c.key)}"${hidden.has(c.key)?'':' checked'}><span class="dot" style="background:${c.color}"></span>${sb(c)}${esc(c.name)}${c.ro?' <small style="color:var(--mute)">읽기 전용</small>':''}</label><span class="cc"><input type="color" class="cp" data-k="${esc(c.key)}" value="${c.color}" aria-label="${esc(c.name)} 색 고르기" title="색 고르기">${c.gColor?`<button type="button" class="cb" data-g="${esc(c.key)}" title="Google 캘린더에서 쓰는 색"${colors[c.key]==='google'?' aria-pressed="true"':''}>Google 색</button>`:''}${colors[c.key]?`<button type="button" class="cb" data-r="${esc(c.key)}" title="자동 색으로 되돌리기">초기화</button>`:''}</span></div>`).join('');
  F('sCals').innerHTML=h;renderDesk();
}
async function renderDesk(){
  const box=F('sDesk');
  if(!TAURI){box.innerHTML='<p class="info">창 설정은 설치한 앱에서만 쓸 수 있어요.</p>';return}
  const c=appCfg||await loadCfg();if(!c)return;
  const radio=(v,label,sub)=>`<label class="ck"><input type="radio" name="wm" value="${v}"${c.mode===v?' checked':''}> ${label} <small>${sub}</small></label>`;
  box.innerHTML='<p class="info">연결</p><p class="cstat">'+esc(connSummary(c))+'</p><button type="button" class="btn" id="sConn">캘린더 연결 설정</button>'
    +'<hr><p class="info">투명도</p>'+`<label class="ck"><input type="range" id="dOp" min="${OP_MIN}" max="100" step="5" value="${opacity()}" aria-label="위젯 불투명도"><span class="opv" id="dOpV">${opacity()}%</span></label>`
    +'<hr><p class="info">일정 알림 <small>시간이 있는 일정만</small></p><div class="bar"><select id="dNoti" aria-label="일정 알림">'+LEADS.map(([v,l])=>`<option value="${v}"${lead()===v?' selected':''}>${l}</option>`).join('')+'</select><button type="button" class="btn" id="dNotiT">알림 시험</button></div>'
    +'<hr><p class="info">데스크톱 위젯</p>'
    +`<label class="ck"><input type="checkbox" id="dAuto"${c.autostart?' checked':''}> Windows 시작할 때 자동 실행</label>`
    +`<label class="ck"><input type="checkbox" id="dKey"${c.shortcut?' checked':''}> 단축키 Alt+Shift+C로 열기</label>`+(c.shortcut&&c.shortcutOk===false?'<p class="info" style="color:var(--acc)">다른 프로그램이 이 단축키를 쓰고 있어서 등록하지 못했어요.</p>':'')
    +'<hr><details id="dAdv"><summary>고급</summary><p class="info">창 위치</p>'+radio('desk','바탕화면에 고정','다른 창 뒤에 깔림')+radio('normal','보통 창','')+radio('top','항상 위에 표시','모든 창 위')+'</details>'
    +`<div class="bar"><small style="color:var(--mute)">버전 ${esc(c.version||'')}</small><span class="sp"></span><button type="button" class="btn danger" id="dQuit">위젯 종료</button></div>`;
  F('dNoti').addEventListener('change',e=>{store.set('notify',e.target.value);soonAt=0;checkNotify()});
  F('dNotiT').addEventListener('click',()=>invoke('notify',{title:'캘린더 위젯',body:'알림이 이렇게 보여요.'}).catch(err=>toast((err&&err.message)||'알림을 띄우지 못했어요.')));
  F('sConn').addEventListener('click',()=>{F('ovS').hidden=true;openConnect()});
  for(const r of box.querySelectorAll('input[name=wm]'))r.addEventListener('change',e=>{if(e.target.checked)setWin({mode:e.target.value})});
  F('dAuto').addEventListener('change',e=>setWin({autostart:e.target.checked}));
  F('dKey').addEventListener('change',e=>setWin({shortcut:e.target.checked}));
  F('dQuit').addEventListener('click',()=>invoke('app_quit').catch(()=>{}));
  const op=F('dOp');
  op.addEventListener('input',()=>{const v=+op.value;F('dOpV').textContent=v+'%';store.set('opacity',v);applyOpacity()});
}
function renderTheme(){
  F('tDes').innerHTML=DESIGNS.map(([k,n,d])=>`<label class="thc"><input type="radio" name="design" value="${k}"${curDesign===k?' checked':''}><div class="pv pv-${k}" aria-hidden="true"><i></i><span><em></em><em></em><em></em><em></em></span></div><b>${n}</b><small>${d}</small></label>`).join('');
  const th=theme();
  F('tMode').innerHTML=[['system','시스템'],['light','라이트'],['dark','다크']].map(([v,l])=>`<label><input type="radio" name="theme" value="${v}"${th===v?' checked':''}><span>${l}</span></label>`).join('');
}
F('bTheme').addEventListener('click',()=>{renderTheme();F('ovT').hidden=false;const c=F('tDes').querySelector('input:checked');(c||F('tClose')).focus()});
F('tClose').addEventListener('click',()=>F('ovT').hidden=true);
F('ovT').addEventListener('click',e=>{if(e.target===F('ovT'))F('ovT').hidden=true});
F('ovT').addEventListener('change',e=>{const t=e.target;if(!t.checked)return;if(t.name==='design'){curDesign=t.value;store.set('design',curDesign)}else if(t.name==='theme'){curTheme=t.value;store.set('theme',curTheme)}else return;applyTheme();cancelAnimationFrame(render.raf);render.raf=requestAnimationFrame(render)});
// 설정 창은 항상 맨 위부터 보이게 연다 (닫기 버튼에 초점을 줘도 스크롤하지 않음)
function openSettings(){renderSettings();F('ovS').hidden=false;const sh=F('ovS').querySelector('.sh');sh.scrollTop=0;F('sClose').focus({preventScroll:true})}
F('bSet').addEventListener('click',openSettings);
F('sClose').addEventListener('click',()=>F('ovS').hidden=true);
F('ovS').addEventListener('click',e=>{if(e.target===F('ovS'))F('ovS').hidden=true});
F('sCals').addEventListener('click',e=>{const b=e.target.closest('.cb');if(!b)return;if(b.dataset.g)colors[b.dataset.g]='google';else delete colors[b.dataset.r];recolor()});
function recolor(){for(const c of st.cals)c.color=pickColor(c.key,c.gColor,c.defColor);store.set('colors',colors);render();renderSettings()}
F('sCals').addEventListener('input',e=>{const k=e.target.classList.contains('cp')&&e.target.dataset.k;if(!k)return;colors[k]=e.target.value;for(const c of st.cals)if(c.key===k)c.color=e.target.value;store.set('colors',colors);render();const d=e.target.closest('.crow').querySelector('.dot');if(d)d.style.background=e.target.value});
F('sCals').addEventListener('change',e=>{if(e.target.classList.contains('cp')){renderSettings();return}if(e.target.name==='clock'){if(e.target.checked){curClock=e.target.value;store.set('clock',curClock);tpAll();render()}return}if(e.target.name==='theme'){if(e.target.checked){curTheme=e.target.value;store.set('theme',curTheme);applyTheme()}return}const k=e.target.dataset.k;if(!k)return;e.target.checked?hidden.delete(k):hidden.add(k);store.set('hidden',[...hidden]);render()});

// ---------- 앱(창·연결) ----------
const OP_MIN=30;
const opacity=()=>{const v=Math.round(+store.get('opacity',100));return v>=OP_MIN&&v<=100?v:100};
// 창 자체가 투명하게 만들어져 있어서, 화면 전체의 불투명도를 낮추면 바탕화면이 비쳐 보인다.
function applyOpacity(){const v=opacity();document.body.style.opacity=v>=100?'':String(v/100);document.documentElement.classList.toggle('op',v<100)}
applyOpacity();
async function loadCfg(){try{appCfg=await invoke('cfg_get');return appCfg}catch(e){return null}}
function connSummary(c){
  const a=[];
  if(c.notion.connected)a.push(`Notion 데이터베이스 ${c.notion.sources.filter(s=>s.enabled&&s.dateProp).length}개`);
  if(c.google.connected)a.push('Google '+(c.google.email||''));
  return a.length?a.join(' · ')+' 연결됨':'아직 연결된 캘린더가 없어요.';
}
async function setWin(patch){
  try{appCfg=await invoke('win_set',{patch})}catch(err){toast((err&&err.message)||'설정을 바꾸지 못했어요.')}
  if(!F('ovS').hidden)renderDesk();
}
// ---------- 업데이트 ----------
let upd=null,updBusy=false;
async function checkUpdate(){
  if(!TAURI)return;
  try{const r=await invoke('update_check');upd=r&&r.version?r:null}catch(e){upd=null}
  F('bUpd').hidden=!upd;if(upd)F('bUpd').title=`새 버전 ${upd.version}이 있어요`;
}
F('bUpd').addEventListener('click',()=>{if(!upd)return;F('uV').textContent=`버전 ${upd.version}을 설치할 수 있어요. 받아서 설치한 뒤 위젯이 다시 시작돼요.`;F('uN').textContent=upd.notes||'';F('uE').hidden=true;F('ovU').hidden=false;F('uGo').focus()});
F('uLater').addEventListener('click',()=>{if(!updBusy)F('ovU').hidden=true});
F('ovU').addEventListener('click',e=>{if(e.target===F('ovU')&&!updBusy)F('ovU').hidden=true});
F('uGo').addEventListener('click',async()=>{
  if(updBusy)return;updBusy=true;F('uGo').disabled=true;F('uGo').textContent='받는 중…';F('uE').hidden=true;
  try{await invoke('update_install')}
  catch(err){F('uE').textContent=(err&&err.message)||'업데이트하지 못했어요.';F('uE').hidden=false}
  finally{updBusy=false;F('uGo').disabled=false;F('uGo').textContent='지금 업데이트'}
});
// ---------- 연결 설정 시트 ----------
function cNote(t){F('cNote').textContent=t||''}
function renderConnect(){
  const c=appCfg;if(!c)return;
  const n=c.notion,g=c.google;
  F('cNs').textContent=n.connected?`연결됨 · 데이터베이스 ${n.sources.length}개를 찾았어요.`:'연결 안 됨';F('cNs').classList.toggle('on',n.connected);
  F('cNadv').hidden=n.connected;F('cNadv').classList.toggle('nosum',!n.builtin);if(!n.builtin)F('cNadv').open=true;
  F('cNL').hidden=n.connected||!n.builtin;F('cNlh').hidden=F('cNL').hidden;F('cNa').hidden=!n.connected;
  F('cNl').innerHTML=!n.connected?'':n.sources.length?'<p class="info" style="margin-top:6px">달력에 보여 줄 데이터베이스</p>'+n.sources.map(s=>{
    const dis=!s.dateProps.length;
    const sel=s.dateProps.length>1?`<select data-src="${esc(s.id)}" aria-label="${esc(s.name)} 날짜 속성">${s.dateProps.map(p=>`<option${p===s.dateProp?' selected':''}>${esc(p)}</option>`).join('')}</select>`:`<small style="color:var(--mute)">${dis?'날짜 속성 없음':esc(s.dateProps[0])}</small>`;
    return `<div class="src"><input type="checkbox" class="ck" data-src="${esc(s.id)}"${s.enabled&&!dis?' checked':''}${dis?' disabled':''} aria-label="${esc(s.name)} 표시" style="width:18px;height:18px;accent-color:var(--pri)"><span>${esc(s.name)}</span>${sel}${dis?'':s.colorProp?`<small class="csync" title="일정 색을 ‘${esc(s.colorProp)}’ 속성에 저장해서 다른 기기에서도 같은 색이 보여요">색 동기화 중</small>`:`<button type="button" class="btn csync" data-color="${esc(s.id)}" title="이 데이터베이스에 ‘위젯 색’ 텍스트 속성을 만들어 일정 색을 저장해요. 다른 기기에서도 같은 색이 보여요.">색 동기화 켜기</button>`}</div>`}).join('')
    :'<p class="help">통합에 공유된 데이터베이스가 없어요. Notion에서 데이터베이스 페이지 ⋯ → 연결 → 이 통합을 추가한 뒤 “다시 불러오기”를 눌러 주세요.</p>';
  F('cGs').textContent=g.connected?`연결됨 · ${g.email||''}`:'연결 안 됨';F('cGs').classList.toggle('on',g.connected);
  F('cGadv').hidden=g.connected;F('cGadv').classList.toggle('nosum',!g.builtin);if(!g.builtin)F('cGadv').open=true;F('cGx').hidden=!g.connected;F('cGb').textContent=g.connected?'다시 로그인':'Google로 로그인';
  if(!g.connected){if(!F('cGi').value)F('cGi').value=g.clientId||'';F('cGk').placeholder=g.hasSecret?'저장됨 (바꿀 때만 입력)':'GOCSPX-…'}
}
async function openConnect(){
  F('ovS').hidden=true;cNote('');await loadCfg();renderConnect();F('ovC').hidden=false;
  setTimeout(()=>(appCfg&&!appCfg.notion.connected?(appCfg.notion.builtin?F('cNlogin'):F('cNt')):F('cClose')).focus(),0);
}
function dropCache(){try{for(const k of Object.keys(localStorage))if(k.startsWith('ncw.cache.'))localStorage.removeItem(k)}catch(e){}}
async function cRun(btn,cmd,args,okMsg){
  if(btn.disabled)return;const label=btn.textContent;btn.disabled=true;btn.textContent='잠시만요…';cNote('');
  try{appCfg=await invoke(cmd,args);if(/disconnect$/.test(cmd))dropCache();renderConnect();if(okMsg)toast(okMsg);refresh();return true}
  catch(err){cNote((err&&err.message)||String(err||'실패했어요.'));return false}
  finally{btn.disabled=false;btn.textContent=label;renderConnect()}
}
F('cNf').addEventListener('submit',async e=>{e.preventDefault();const t=F('cNt').value.trim();if(!t){cNote('토큰을 붙여 넣어 주세요.');return}
  if(await cRun(F('cNb'),'notion_connect',{token:t},'Notion을 연결했어요.'))F('cNt').value=''});
F('cNlogin').addEventListener('click',async e=>{
  const btn=e.currentTarget;cNote('브라우저에서 Notion 로그인을 마치면 여기로 돌아와요.');F('cNc').hidden=false;
  try{if(await cRun(btn,'notion_login',{},'Notion에 로그인했어요.'))cNote('')}finally{F('cNc').hidden=true}
});
F('cNc').addEventListener('click',()=>{invoke('login_cancel').catch(()=>{})});
F('cNr').addEventListener('click',e=>cRun(e.currentTarget,'notion_reload',{},'목록을 새로 불러왔어요.'));
F('cNx').addEventListener('click',e=>cRun(e.currentTarget,'notion_disconnect',{},'Notion 연결을 해제했어요.'));
F('cNl').addEventListener('click',e=>{const b=e.target.closest('button[data-color]');if(b)cRun(b,'notion_add_color',{id:b.dataset.color},'색 동기화를 켰어요. 이 데이터베이스에 ‘위젯 색’ 속성이 생겼어요.')});
F('cNl').addEventListener('change',async e=>{const t=e.target,id=t.dataset.src;if(!id)return;
  const s=appCfg.notion.sources.find(x=>x.id===id);if(!s)return;
  const patch=t.tagName==='SELECT'?{id,enabled:s.enabled,dateProp:t.value}:{id,enabled:t.checked,dateProp:s.dateProp};
  try{appCfg=await invoke('notion_set_source',patch);renderConnect();refresh()}catch(err){cNote((err&&err.message)||'바꾸지 못했어요.')}});
F('cGb').addEventListener('click',async e=>{
  const btn=e.currentTarget; // await 뒤에는 e.currentTarget이 null이 된다
  const g=appCfg&&appCfg.google;
  if(!g||!g.connected){const id=F('cGi').value.trim(),k=F('cGk').value.trim();
    const own=!g.builtin||id||k; // 기본 로그인이 있으면 직접 넣은 값이 있을 때만 그 값을 쓴다
    if(own&&!id){cNote('클라이언트 ID를 넣어 주세요.');return}
    if(own&&!k&&!g.hasSecret){cNote('클라이언트 보안 비밀을 넣어 주세요.');return}
    if(own)try{appCfg=await invoke('google_set_client',{clientId:id,clientSecret:k})}catch(err){cNote((err&&err.message)||'저장하지 못했어요.');return}
    F('cGk').value='';}
  cNote('브라우저에서 Google 로그인을 마치면 여기로 돌아와요.');
  F('cGc').hidden=false;
  try{await cRun(btn,'google_connect',{},'Google 캘린더를 연결했어요.')}finally{F('cGc').hidden=true}
});
F('cGc').addEventListener('click',()=>{invoke('login_cancel').catch(()=>{})});
F('cGx').addEventListener('click',e=>cRun(e.currentTarget,'google_disconnect',{},'Google 연결을 해제했어요.'));
F('cClose').addEventListener('click',()=>F('ovC').hidden=true);
F('ovC').addEventListener('click',e=>{if(e.target===F('ovC'))F('ovC').hidden=true;const a=e.target.closest('a[data-url]');if(a){e.preventDefault();invoke('open_url',{url:a.dataset.url}).catch(()=>{})}});
// 일정의 "Notion에서 열기" 같은 바깥 링크는 기본 브라우저로 연다.
document.addEventListener('click',e=>{const a=e.target.closest('a[href^="https://"]');if(a&&TAURI){e.preventDefault();invoke('open_url',{url:a.href}).catch(()=>{})}});
document.addEventListener('contextmenu',e=>{if(!/INPUT|TEXTAREA/.test(e.target.tagName))e.preventDefault()});

// ---------- start ----------
setInterval(()=>{const t=sod(new Date());if(+t!==+today){const was=+st.month===+som(today);today=t;if(was&&+som(t)!==+st.month){st.month=som(t);st.sel=ymd(t);watch();return}}render()},60000);
render();
if(TAURI){
  mcp=backend;
  TAURI.event.listen('app-event',ev=>{const k=ev.payload;
    if(k==='refresh')refresh();
    else if(k==='settings'){F('ovC').hidden=true;openSettings()}
    else if(k==='connect')openConnect()});
  setInterval(checkNotify,20000);setTimeout(checkNotify,3000);
  setTimeout(checkUpdate,8000);setInterval(checkUpdate,6*36e5);
  loadCfg().then(c=>{watch();if(c&&!c.notion.connected&&!c.google.connected)openConnect()});
}else{st.loading=false;st.err={code:'none',message:'설치한 앱에서 열어야 캘린더를 불러올 수 있어요.'};render()}
}
