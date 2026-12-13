
var DATA=JSON.parse(document.getElementById("data").textContent);
var $=function(s,p){return (p||document).querySelector(s)},NS="http://www.w3.org/2000/svg";
function el(t,a,p){var e=document.createElementNS(NS,t);for(var k in a)e.setAttribute(k,a[k]);if(p)p.appendChild(e);return e}
function h(t,c,txt,p){var e=document.createElement(t);if(c)e.className=c;if(txt!=null)e.textContent=txt;if(p)p.appendChild(e);return e}
var V=DATA.versions,byId=new Map(V.map(function(v){return [v.id,v]})),L=DATA.streams,laneOf=new Map(L.map(function(l){return [l.id,l]}));
function T(s){return new Date(s).getTime()}
var DAY=864e5;
function fmt(s){return new Date(s).toLocaleDateString("en-GB",{day:"numeric",month:"short"})}
function tm(s){return new Date(s).toLocaleTimeString("en-GB",{hour:"2-digit",minute:"2-digit"})}
function fmtT(s){return fmt(s)+", "+tm(s)}
var times=V.map(function(v){return T(v.first)}).concat(DATA.emails.filter(function(e){return e.sent}).map(function(e){return T(e.sent)}));
var t0=Math.min.apply(null,times)-3*DAY,t1=Math.max.apply(null,times)+5*DAY;
var HEAD=232,CW=48,CH=31,ROW=60,TOP=50,pxDay=24,sel=null,side=null;
var SHOW=/[#&]hidden=1/.test(location.hash);
var TALL=new Set();(function(){var m=location.hash.match(/[#&]tall=([^&]*)/);if(m)m[1].split(",").forEach(function(i){try{i=decodeURIComponent(i)}catch(e){}if(laneOf.has(i))TALL.add(i)})})();
function off(v){return !!(v.hidden||laneOf.get(v.stream).hidden)}
function vis(v){return SHOW||!off(v)}
function lvis(l){return l.versions.some(function(i){return vis(byId.get(i))})}
function seen(id){var a=byId.get(id),n=0;while(a&&!vis(a)&&n++<60)a=a.links[0]?byId.get(a.links[0].from):null;return a||null}
var STREAM={active:["●","Active"],quiet:["◐","Quiet"],closed:["○","Closed"]};
var STATUS={draft:"Draft","in-review":"In review",sent:"Sent",final:"Final"};
var KIND={revision:"next version of",built:"built from",draws:"also takes pages from",related:"same name, little shared text"};
var hue=0;L.forEach(function(l){l.color=0});L.slice().sort(function(a,b){return (b.named-a.named)||(b.versions.length-a.versions.length)}).forEach(function(l){if(hue<8&&(l.named||l.versions.length>1))l.color=++hue});
function col(l){return "var(--s"+l.color+")"}
function statusText(l){return STREAM[l.status][1]+(l.status==="active"?" · ":" since ")+fmt(l.to)}
V.forEach(function(v){v.kids=[]});
V.forEach(function(v){v.links=v.links.filter(function(p){return byId.has(p.from)});v.links.forEach(function(p){byId.get(p.from).kids.push({id:v.id,kind:p.kind})})});
function X(t){return HEAD+(T(t)-t0)/DAY*pxDay}
function layout(){var y=TOP;V.forEach(function(v){v.x=null;v.r=null});L.forEach(function(l){l.on=lvis(l);if(!l.on)return;var rows=[];var vs=l.versions.map(function(i){return byId.get(i)}).filter(vis).sort(function(a,b){return T(a.first)-T(b.first)});
 l.tall=TALL.has(l.id)&&vs.length>1;l.many=vs.length>1;
 vs.forEach(function(v,n){v.x=X(v.first);var r=0,par=v.links[0]&&seen(v.links[0].from);
  if(l.tall)r=n;else if(par&&par.stream===v.stream&&par.r!=null&&(rows[par.r]==null?-1e9:rows[par.r])+8<=v.x)r=par.r;else{r=0;while((rows[r]==null?-1e9:rows[r])+8>v.x)r++}
  rows[r]=v.x+CW;v.r=r});
 l.y=y;l.h=Math.max(Math.max(1,rows.length)*ROW+30,96);vs.forEach(function(v){v.y=l.y+14+v.r*ROW});y+=l.h});return y}
function draw(){var H=layout(),W=X(new Date(t1).toISOString())+60,svg=$("#svg");svg.innerHTML="";svg.setAttribute("width",W);svg.setAttribute("height",H+20);
 $("#stage").style.width=W+"px";$("#stage").style.height=(H+20)+"px";
 var defs=el("defs",{},svg),ax=el("g",{"class":"axis"},svg);
 for(var d=new Date(t0);d.getTime()<t1;d=new Date(d.getTime()+DAY)){var x=X(d.toISOString());
  if(d.getDate()===1){el("line",{"class":"mo",x1:x,x2:x,y1:30,y2:H},ax);el("text",{"class":"mon",x:x+6,y:20},ax).textContent=d.toLocaleDateString("en-GB",{month:"long",year:"numeric"})}
  else if(d.getDay()===1){el("line",{"class":"wk",x1:x,x2:x,y1:36,y2:H},ax);if(pxDay>=9)el("text",{x:x+3,y:36},ax).textContent=d.getDate()}}
 var mg=el("g",{"class":"meet"},svg);DATA.meetings.forEach(function(m){if(!m.date)return;var x=X(m.date);el("line",{x1:x,x2:x,y1:TOP-4,y2:H},mg);var t=el("text",{x:x-4,y:TOP-8},mg);t.textContent="◆";el("title",{},t).textContent="Meeting: "+m.title+" ("+fmt(m.date)+")"});
 var lg=el("g",{},svg),pg=el("g",{},svg),eg=el("g",{},svg),ng=el("g",{},svg);
 var heads=$("#heads");heads.innerHTML="";
 L.forEach(function(l){if(!l.on)return;el("line",{"class":"lane-line",x1:0,x2:W,y1:l.y,y2:l.y},lg);
  var hd=h("div","head"+(l.named?"":" auto")+(l.hidden?" off":""),null,heads);var nv=l.versions.filter(function(i){return vis(byId.get(i))}).length,nh=l.versions.length-nv;hd.style.top=l.y+"px";hd.style.height=l.h+"px";
  var nm=h("div","nm",null,hd);var dot=h("span","dot",null,nm);dot.style.background=col(l);h("span",null,l.name,nm);
  h("div","meta",nv+" version"+(nv>1?"s":"")+" · "+l.emails+" emails"+(nh?" · "+nh+" hidden":""),hd);
  var pl=h("span","pill",null,hd);h("i",null,l.hidden?"⊘":STREAM[l.status][0],pl);h("span",null,l.hidden?"Hidden":statusText(l),pl);
  if(l.many){var tg=h("span","rows"+(l.tall?" on":""),"↕",hd);tg.title=l.tall?"Back to compact rows":"Make the lane taller: one document per row, in the order they came";tg.onclick=function(e){e.stopPropagation();setTall([l.id],!l.tall)}}
  hd.onclick=function(){showLane(l)};hd.oncontextmenu=function(e){laneMenu(e,l)};
  var g=el("g",{"class":"pulse"},pg);DATA.emails.forEach(function(e){if(e.stream===l.id&&e.sent)el("rect",{x:X(e.sent)-1,y:l.y+l.h-12,width:2,height:e.files?9:5,rx:1,fill:col(l)},g)})});
 V.forEach(function(v){if(!vis(v))return;v.links.forEach(function(p){var a=seen(p.from),l=laneOf.get(v.stream);if(!a)return;var far=a.id!==p.from;var x1=a.x+CW,y1=a.y+CH/2,x2=v.x,y2=v.y+CH/2,dx=Math.max(26,Math.abs(x2-x1)/2);
  var weak=p.kind==="draws"||p.kind==="related";
  el("path",{"class":"edge "+(weak?"draws":p.strong&&!far?"":"derived"),"data-a":a.id,"data-b":v.id,stroke:weak?"var(--muted)":col(l),d:"M"+x1+","+y1+" C"+(x1+dx)+","+y1+" "+(x2-dx)+","+y2+" "+x2+","+y2},eg)})});
 V.forEach(function(v,n){if(!vis(v))return;var l=laneOf.get(v.stream),hist=v.sightings.every(function(q){return q.archived}),g=el("g",{"class":"node "+(v.current?"current":"old")+(hist?" hist":"")+(off(v)?" off":""),"data-id":v.id,transform:"translate("+v.x+","+v.y+")"},ng);
  var cp=el("clipPath",{id:"c"+n},defs);el("rect",{width:CW,height:CH,rx:5},cp);
  el("rect",{"class":"frame",width:CW,height:CH,rx:5,stroke:col(l),"stroke-dasharray":hist?"3 3":"none"},g);
  if(v.cover)el("image",{href:v.cover,opacity:hist?0.45:1,width:CW-3,height:CH-3,x:1.5,y:1.5,preserveAspectRatio:"xMidYMin slice","clip-path":"url(#c"+n+")"},g);
  else el("text",{"class":"fmt",x:CW/2,y:CH/2+3},g).textContent=(v.formats[0]||"file").toUpperCase();
  el("rect",{"class":"frame",width:CW,height:CH,rx:5,stroke:col(l),style:"fill:none","stroke-dasharray":hist?"3 3":"none"},g);
  el("text",{x:CW/2,y:CH+11},g).textContent=off(v)?"hidden":hist?"history":(v.label||fmt(v.first)).slice(0,11);
  el("text",{"class":"tm",x:CW/2,y:CH+21},g).textContent=tm(v.first);
  if(v.sightings.length>1){el("circle",{cx:CW-2,cy:2,r:8,fill:col(l),stroke:"var(--surface)","stroke-width":2},g);el("text",{x:CW-2,y:5.5,style:"fill:#fff;font-weight:700;font-size:9px"},g).textContent=v.sightings.length}
  g.onclick=function(){select(v.id)};g.oncontextmenu=function(e){menu(e,v)};g.onmousemove=function(e){tip(e,v)};g.onmouseleave=function(){$("#tip").style.display="none"}});
 stats();mark()}
function stats(){var s=$("#stats"),vv=V.filter(vis);s.innerHTML="";[["workstreams",L.filter(lvis).length],["versions",vv.length],["files",vv.reduce(function(n,v){return n+v.sightings.length},0)],["emails",DATA.emails.length],["meetings",DATA.meetings.length]].forEach(function(z){var e=h("span",null,null,s);h("b",null,z[1],e);e.append(" "+z[0])});
 var n=L.filter(function(l){return l.hidden}).length+V.filter(function(v){return v.hidden}).length,b=$("#hid");b.style.display=n?"":"none";b.textContent=(SHOW?"Hidden Shown":"Show Hidden")+" ("+n+")";b.title=SHOW?"The workstreams and documents you hid are drawn, faded. Click to leave them out.":"Draw the workstreams and documents you hid, faded.";
 var many=L.filter(function(l){return l.on&&l.many}),r=$("#rows"),all=many.length>0&&many.every(function(l){return l.tall});r.style.display=many.length?"":"none";r.textContent=all?"Compact Lanes":"Tall Lanes";r.title=all?"Every lane back to compact rows":"Every lane taller: one document per row, in the order they came";r.onclick=function(){setTall(many.map(function(l){return l.id}),!all)}}
function setTall(ids,on){ids.forEach(function(i){if(on)TALL.add(i);else TALL.delete(i)});draw();send({tall:Array.from(TALL)})}
function again(){if(sel!=null){showVersion(byId.get(sel));return}if(side&&typeof side==="object"&&lvis(side))showLane(side);else overview()}
function setShow(on,quiet){SHOW=on;if(sel!=null&&!vis(byId.get(sel)))sel=null;draw();again();if(!quiet)send({showHidden:on})}
function hide(ids,on){var id="h"+(++asked);waiting[id]=function(r){if(!r.ok)return;ids.forEach(function(i){if(laneOf.has(i))laneOf.get(i).hidden=on;else if(byId.has(i))byId.get(i).hidden=on});
  if(sel!=null&&!vis(byId.get(sel)))sel=null;draw();again()};send({hide:ids,on:on,id:id})}
function place(m,e){m.style.display="block";m.style.left=Math.min(e.clientX,innerWidth-m.offsetWidth-8)+"px";m.style.top=Math.min(e.clientY,innerHeight-m.offsetHeight-8)+"px"}
function laneMenu(e,l){e.preventDefault();e.stopPropagation();$("#tip").style.display="none";if(!bridged()&&!l.many)return;var m=$("#menu");m.innerHTML="";h("small",null,l.name,m);
 if(l.many){var t=h("div",null,l.tall?"Compact Rows":"One Document per Row",m);t.onclick=function(){m.style.display="none";setTall([l.id],!l.tall)}}
 if(bridged()){var d=h("div",null,l.hidden?"Show This Workstream Again":"Hide This Workstream",m);d.onclick=function(){m.style.display="none";hide([l.id],!l.hidden)}}place(m,e)}
function tip(e,v){var t=$("#tip");t.innerHTML="";h("b",null,v.name,t);var s=v.sightings[0];
 h("span",null,fmtT(v.first)+" · "+(v.pages||"–")+" pages"+(s.from?" · "+s.from:"")+(v.sightings.length>1?" · in "+v.sightings.length+" emails":"")+(v.sightings.every(function(q){return q.archived})?" · in History":""),t);
 if(v.changes)h("div",null,"vs previous: "+v.changes.changed+" changed, "+v.changes.added+" new, "+v.changes.removed.length+" removed",t).style.color="var(--ink2)";
 t.style.display="block";t.style.left=Math.min(e.clientX+14,innerWidth-340)+"px";t.style.top=(e.clientY+16)+"px"}
function lineage(id){var s=new Set([id]);function up(i){byId.get(i).links.forEach(function(p){if(!s.has(p.from)){s.add(p.from);up(p.from)}})}function dn(i){byId.get(i).kids.forEach(function(k){if(!s.has(k.id)){s.add(k.id);dn(k.id)}})}up(id);dn(id);return s}
function mark(){var svg=$("#svg");svg.classList.toggle("dim",sel!=null);if(sel==null)return;var s=lineage(sel);
 svg.querySelectorAll(".node").forEach(function(n){var i=n.dataset.id;n.classList.toggle("lit",s.has(i));n.classList.toggle("sel",i===sel)});
 svg.querySelectorAll(".edge").forEach(function(e){e.classList.toggle("lit",s.has(e.dataset.a)&&s.has(e.dataset.b))})}
function select(id,scroll){if(!vis(byId.get(id)))setShow(true);sel=id;mark();showVersion(byId.get(id));if(scroll){var v=byId.get(id),sc=$("#scroll");sc.scrollTo({left:v.x-sc.clientWidth/2,top:v.y-sc.clientHeight/2,behavior:"smooth"})}}
function short(v){return (v.label?v.label+" · ":"")+v.name.replace(/\.\w+$/,"")}
function linkTo(p,v,kind){var a=h("div","link",null,p);var d=h("span","sw",null,a);d.style.background=col(laneOf.get(v.stream));h("span",null,short(v).slice(0,52),a);h("small",null,(kind?kind+" · ":"")+fmtT(v.first),a);a.onclick=function(){select(v.id,true)}}
function send(what){try{window.webkit.messageHandlers.worktree.postMessage(what);return true}catch(e){return false}}
function bridged(){return !!(window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.worktree)}
function newest(v,f){return v.sightings.filter(function(q){return q.name.toLowerCase().endsWith("."+f)}).pop()}
function attached(v){return v.sightings.filter(function(q){return q.email})}
function earlier(v){var seen=new Set(),out=[];function up(x){x.links.forEach(function(p){if(p.kind!=="revision"&&p.kind!=="built")return;if(seen.has(p.from))return;seen.add(p.from);var u=byId.get(p.from);out.push(u);up(u)})}up(v);return out}
function menu(e,v){e.preventDefault();$("#tip").style.display="none";if(!bridged())return;var m=$("#menu");m.innerHTML="";h("small",null,v.name,m);
 function item(label,what){var d=h("div",null,label,m);d.onclick=function(){m.style.display="none";if(typeof what==="function")what();else send(what)}}
 v.formats.forEach(function(f){var x=newest(v,f);if(x)item("Open the "+f.toUpperCase(),{open:x.file})});
 var mail=attached(v);if(mail.length)item(mail.length>1?"Show the Latest Email It Came With":"Show the Email It Came With",{email:mail[mail.length-1].email});
 var files=mail.filter(function(q){return !q.archived});
 if(mail.length){h("hr",null,null,m);
  var docs=mail.filter(function(q){return q.document});
  if(docs.length)item("Unmark as Document",{mark:docs.map(function(q){return q.file}),document:false,version:v.id});
  else{var best=v.formats.indexOf("pdf")>=0?newest(v,"pdf"):mail[mail.length-1];if(best&&best.email)item("Mark as Document",{mark:[best.file],document:true,version:v.id})}
  var old=[],n=0;earlier(v).forEach(function(u){var fs=attached(u).filter(function(q){return !q.archived&&!q.document});if(fs.length){n++;fs.forEach(function(q){old.push(q.file)})}});
  if(old.length)item("Move the "+n+" Earlier Version"+(n>1?"s":"")+" to History…",{archive:old,versions:n,name:v.name,version:v.id});
  if(files.length)item("Move This Version to History",{archive:files.map(function(q){return q.file}),versions:0,name:v.name,version:v.id});
  var back=mail.filter(function(q){return q.archived});
  if(back.length)item("Move Back From History",{unarchive:back.map(function(q){return q.file}),version:v.id})}
 h("hr",null,null,m);item(v.hidden?"Show This Document Again":"Hide This Document",function(){hide([v.id],!v.hidden)});
 var vl=laneOf.get(v.stream);if(vl.hidden)item("Show Its Workstream Again",function(){hide([vl.id],false)});
 place(m,e)}
document.addEventListener("click",function(){$("#menu").style.display="none"});
document.addEventListener("keydown",function(e){if(e.key==="Escape"){$("#menu").style.display="none";$("#light").style.display="none"}});
$("#scroll").addEventListener("scroll",function(){$("#menu").style.display="none"});
function showVersion(v){var s=$("#side"),l=laneOf.get(v.stream);side="v";s.innerHTML="";s.scrollTop=0;
 var c=h("div","crumb",null,s);var d=h("span","sw",null,c);d.style.background=col(l);h("span",null,l.name+"  ›",c);c.onclick=function(){sel=null;mark();showLane(l)};
 h("h2",null,v.name,s);var kv=h("div","kv",null,s);
 if(v.status)h("span","tag st",STATUS[v.status],kv);
 h("span","tag"+(v.current?" now":""),v.current?"● Current in its workstream":"○ A later one replaced it",kv);
 if(off(v))h("span","tag",v.hidden?"Hidden":"In a hidden workstream",kv);
 if(v.label)h("span","tag",v.label,kv);h("span","tag",fmtT(v.first),kv);if(v.pages)h("span","tag",v.pages+" pages",kv);h("span","tag",v.formats.join(" + ").toUpperCase()||"FILE",kv);
 if(v.sightings.some(function(x){return x.document}))h("span","tag","Document of the node",kv);if(v.sightings.every(function(x){return x.archived}))h("span","tag","In History",kv);
 if(window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.worktree){v.formats.forEach(function(f){var x=v.sightings.filter(function(q){return q.name.toLowerCase().endsWith("."+f)}).pop();if(!x)return;var b=h("button","open","Open the "+f.toUpperCase(),s);b.onclick=function(){send({open:x.file})}})}
 if(v.cover){var im=h("img","cover",null,s);im.src=v.cover}
 if(v.change)h("div","said",v.change,s);
 if(v.links.length){var p0=byId.get(v.links[0].from),built=v.links[0].kind!=="revision",gone=built?"not taken":"removed";h("h3",null,(built?"Compared with ":"What changed since ")+(p0.label||fmt(p0.first)),s);
  if(built)h("div","note","Made from “"+short(p0)+"” ("+p0.pages+" pages), not the next version of it: its pages that are not here were left out, not deleted.",s).style.marginBottom="8px";
  if(v.changes){var k=v.changes,same=k.same;
   var bar=h("div","bar",null,s);[["same",same],["changed",k.changed],["new",k.added],["removed",k.removed.length]].forEach(function(z){if(z[1]){var b=h("span",null,null,bar);b.style.flex=z[1];b.style.background="var(--"+z[0]+")"}});
   var sm=h("div","sum",null,s);[["same","unchanged",same],["changed","changed",k.changed],["new","new",k.added],["removed",gone,k.removed.length]].forEach(function(z){var e=h("div",null,null,sm);var w=h("span","sw",null,e);w.style.background="var(--"+z[0]+")";h("b",null,z[2],e);h("span",null,z[1],e)});
   h("div","cap","The "+k.pages.length+" page"+(k.pages.length>1?"s":"")+" of this version",s);
   var st=h("div","strip",null,s),st2=null;
   if(k.removed.length){h("div","cap","Pages of “"+short(p0).slice(0,40)+"” that are not in this version (its page numbers)",s);st2=h("div","strip",null,s)}
   var box=h("div",null,null,s);
   function pick(e,fn){s.querySelectorAll(".pg.on").forEach(function(x){x.classList.remove("on")});e.classList.add("on");fn()}
   k.pages.forEach(function(p){var e=h("div","pg "+p.state,p.page,st);e.title=(v.titles[p.page-1]||"")+(p.state==="changed"?" — was page "+p.was:p.state==="same"&&p.was!==p.page?" — the same as page "+p.was+" there":"");e.onclick=function(){pick(e,function(){showPage(box,v,p,p0)})}});
   k.removed.forEach(function(n){var e=h("div","pg removed",n,st2);e.title=(built?"Not taken: ":"Removed: ")+"page "+n+" there — "+(p0.titles[n-1]||"");e.onclick=function(){pick(e,function(){showPage(box,p0,{page:n,state:"removed"},null)})}});
   var first=k.pages.find(function(p){return p.state==="changed"})||k.pages.find(function(p){return p.state==="new"});
   if(first){st.children[first.page-1].classList.add("on");showPage(box,v,first,p0)}else h("div","note","The text of every page is the same as in the version before. Click a page to see it.",box)}
  else h("div","note","The pages of one of the two could not be read (a picture, a protected message, an attached email).",s)}
 else{h("h3",null,"Where it starts",s);h("div","note","Nothing earlier in this node shares text with it: a line starts here.",s)}
 if(v.links.length){h("h3",null,"Comes from",s);v.links.forEach(function(p){linkTo(s,byId.get(p.from),KIND[p.kind])})}
 if(v.kids.length){h("h3",null,"Leads to",s);v.kids.forEach(function(k){linkTo(s,byId.get(k.id),k.kind==="revision"?"next version":k.kind==="built"?"built on it":k.kind==="draws"?"takes pages":"same name")})}
 h("h3",null,v.sightings.length>1?"Travelled in "+v.sightings.length+" emails":"Came with",s);
 v.sightings.forEach(function(x){var r=h("div","row",null,s);h("div","d",fmt(x.at),r);var b=h("div",null,null,r);
  h("div","who",x.from?x.from+(x.to.length?"  →  "+x.to.slice(0,3).join(", ")+(x.to.length>3?" …":""):""):"Written in the node",b);h("div","sj",x.subject||x.name,b);
  if(x.email&&send!==null){r.style.cursor="pointer";r.title="Show the email";r.onclick=function(){send({email:x.email})}}})}
function words(t){return (t||"").split(/\s+/).filter(Boolean).slice(0,420)}
var waiting={},asked=0,drawn={};
window.worktreeReply=function(r){var cb=waiting[r.id];if(cb){delete waiting[r.id];cb(r)}};
function light(shots){var l=$("#light");l.innerHTML="";shots.forEach(function(x){if(!x.src)return;var f=h("figure",null,null,l);var im=h("img",null,null,f);im.src=x.src;h("figcaption",null,x.label+" · "+x.name+" · page "+x.page,f)});l.style.display="flex"}
$("#light").onclick=function(){$("#light").style.display="none"};
function shots(box,list){if(!bridged())return;var wrap=h("div","shots",null,box);
 var cells=list.map(function(x){var c=h("div","shot",null,wrap);h("span",null,x.label,c);x.note=h("em",null,"Drawing the page…",c);x.cell=c;x.src=drawn[x.version+":"+x.page]||null;return c});
 function show(){list.forEach(function(x){if(!x.src)return;x.note.remove();var im=h("img",null,null,x.cell);im.src=x.src;x.cell.onclick=function(){light(list)}})}
 var need=list.filter(function(x){return !x.src});if(!need.length){show();return}
 var id="p"+(++asked);waiting[id]=function(r){list.forEach(function(x){var got=(r.pictures||[]).find(function(g){return g.version===x.version&&g.page===x.page});
   if(got&&got.src){x.src=got.src;drawn[x.version+":"+x.page]=got.src}else if(!x.src)x.note.textContent=r.error||"This page has no picture (only a PDF or a PowerPoint file has).";});show()};
 send({pictures:need.map(function(x){return {version:x.version,page:x.page}}),id:id})}
function showPage(box,v,p,prev){box.innerHTML="";
 shots(box,p.state==="changed"&&prev?[{version:prev.id,page:p.was,label:"Before",name:prev.name},{version:v.id,page:p.page,label:"Now",name:v.name}]:[{version:v.id,page:p.page,label:p.state==="new"?"New page":p.state==="removed"?"Earlier · page "+p.page:"Page "+p.page,name:v.name}]);
 var b=h("div","pagebox",null,box);
 h("span","t","Page "+p.page+(p.state==="changed"?" (was page "+p.was+")":p.state==="new"?" — new":p.state==="removed"?" of the earlier one — not in this version":p.state==="same"&&p.was&&p.was!==p.page?" (the same as page "+p.was+" of the earlier one)":"")+": "+(v.titles[p.page-1]||""),b);
 var cur=words((DATA.text[v.id]||[])[p.page-1]);if(p.state!=="changed"||!prev){h("span",null,cur.join(" ")||"(no text on this page)",b);return}
 var old=words((DATA.text[prev.id]||[])[p.was-1]),n=old.length,m=cur.length,D=[];for(var i=0;i<=n;i++)D.push(new Uint16Array(m+1));
 for(i=n-1;i>=0;i--)for(var j=m-1;j>=0;j--)D[i][j]=old[i]===cur[j]?D[i+1][j+1]+1:Math.max(D[i+1][j],D[i][j+1]);
 var out=[];function push(k,w){var z=out[out.length-1];if(z&&z[0]===k)z[1].push(w);else out.push([k,[w]])}
 i=0;j=0;while(i<n&&j<m){if(old[i]===cur[j]){push("",cur[j]);i++;j++}else if(D[i+1][j]>=D[i][j+1])push("del",old[i++]);else push("ins",cur[j++])}
 while(i<n)push("del",old[i++]);while(j<m)push("ins",cur[j++]);
 out.forEach(function(z){h(z[0]||"span",null,z[1].join(" ")+" ",b)})}
function showLane(l){var s=$("#side");side=l;s.innerHTML="";s.scrollTop=0;var c=h("div","crumb",null,s);h("span",null,"‹  All workstreams",c);c.onclick=overview;
 h("h2",null,l.name,s);var kv=h("div","kv",null,s);h("span","tag st",STREAM[l.status][0]+" "+statusText(l),kv);h("span","tag",l.versions.length+" versions",kv);h("span","tag",l.emails+" emails",kv);h("span","tag",fmt(l.from)+" – "+fmt(l.to),kv);
 if(!l.named)h("span","tag","Found by the tool, not named yet",kv);if(l.hidden)h("span","tag","Hidden",kv);
 if(l.about)h("div","note",l.about,s).style.marginTop="10px";
 var vs=l.versions.map(function(i){return byId.get(i)}).filter(vis);
 h("h3",null,"Where it stands",s);vs.filter(function(v){return v.current}).sort(function(a,b){return T(b.first)-T(a.first)}).slice(0,6).forEach(function(v){linkTo(s,v,v.status?STATUS[v.status]:"current")});
 h("h3",null,"The road so far",s);vs.forEach(function(v){var r=h("div","row",null,s);r.style.cursor="pointer";h("div","d",fmtT(v.first),r);var b=h("div",null,null,r);h("div","who",short(v),b);
  var from=v.sightings[0].from?" · from "+v.sightings[0].from:"";
  h("div","sj",v.change||(v.changes?v.changes.changed+" changed · "+v.changes.added+" new · "+v.changes.removed.length+" removed"+from:from.slice(3)),b);r.onclick=function(){select(v.id,true)}});
 if(l.people.length){h("h3",null,"People",s);h("div","note",l.people.map(function(p){return p.name+" ("+p.emails+")"}).join(" · "),s)}}
function overview(){sel=null;side="o";mark();var s=$("#side");s.innerHTML="";h("h2",null,"How to read this",s);
 h("div","note","Each row is a workstream. Each card is one version of a document, on the day it first appeared; the number on a card says in how many emails it travelled. Lines show what each version was made from. Click a card to see what changed since the one before it.",s).style.marginTop="6px";
 var lg=h("div","legend",null,s);[["","next version / built from"],["d","takes pages from / same name"]].forEach(function(z){var e=h("span",null,null,lg);h("i","ln "+z[0],null,e);h("span",null,z[1],e)});
 var l2=h("div","legend",null,s);[["same","unchanged page"],["changed","changed"],["new","new"],["removed","removed"]].forEach(function(z){var e=h("span",null,null,l2);var w=h("i","sw",null,e);w.style.background="var(--"+z[0]+")";h("span",null,z[1],e)});
 if(!DATA.saved)h("div","said","These lines are what the tool found by comparing the files. Ask the assistant to name the workstreams, group the lines that belong together and say where each stands.",s);
 h("h3",null,"Workstreams",s);L.filter(lvis).forEach(function(l){var a=h("div","link",null,s);var d=h("span","sw",null,a);d.style.background=col(l);h("span",null,l.name.slice(0,44),a);h("small",null,STREAM[l.status][0]+" "+STREAM[l.status][1],a);a.onclick=function(){showLane(l)}});
 h("h3",null,"Changed most recently",s);V.filter(vis).sort(function(a,b){return T(b.first)-T(a.first)}).slice(0,6).forEach(function(v){linkTo(s,v)});
 var hl=L.filter(function(l){return l.hidden}),hv=V.filter(function(v){return v.hidden});if(!hl.length&&!hv.length)return;
 h("h3",null,"Hidden",s);h("div","note",(SHOW?"Drawn faded on the canvas.":"Not drawn on the canvas.")+(bridged()?" Click one to show it again; a right-click on a workstream or a document hides it.":""),s).style.marginBottom="8px";
 function row(name,what,id){var a=h("div","link",null,s);h("span",null,name.slice(0,46),a);h("small",bridged()?"again":null,what+(bridged()?" · show again":""),a);if(bridged())a.onclick=function(){hide([id],false)}}
 hl.forEach(function(l){row(l.name,"workstream",l.id)});hv.forEach(function(v){row(short(v),"document",v.id)})}
$("#title").textContent=DATA.title;
$("#hid").onclick=function(){setShow(!SHOW)};
function zoom(f){var sc=$("#scroll"),mid=(sc.scrollLeft+sc.clientWidth/2-HEAD)/pxDay;pxDay=Math.max(4,Math.min(90,pxDay*f));draw();sc.scrollLeft=mid*pxDay+HEAD-sc.clientWidth/2}
$("#zi").onclick=function(){zoom(1.4)};$("#zo").onclick=function(){zoom(1/1.4)};
$("#fit").onclick=function(){pxDay=Math.max(4,($("#scroll").clientWidth-HEAD-80)/((t1-t0)/DAY));draw();$("#scroll").scrollLeft=0};
$("#latest").onclick=function(){$("#scroll").scrollTo({left:1e6,behavior:"smooth"})};
$("#scroll").addEventListener("wheel",function(e){if(e.ctrlKey||e.metaKey){e.preventDefault();zoom(e.deltaY<0?1.15:1/1.15)}},{passive:false});
document.addEventListener("keydown",function(e){if(sel==null)return;var v=byId.get(sel);if(e.key==="ArrowLeft"&&v.links[0])select(v.links[0].from,true);if(e.key==="ArrowRight"&&v.kids[0])select(v.kids[0].id,true);if(e.key==="Escape")overview()});
if(V.length){draw();overview();var m=location.hash.match(/[#&]v=([0-9a-f]+)/);if(m&&byId.has(m[1])&&vis(byId.get(m[1]))){select(m[1]);var v0=byId.get(m[1]),sc0=$("#scroll");sc0.scrollLeft=v0.x-sc0.clientWidth*.6;sc0.scrollTop=v0.y-sc0.clientHeight/2}else $("#scroll").scrollLeft=1e6}
else{stats();h("div","empty","This node has no saved attachments or documents to follow yet.",$("#scroll"));$("#side").style.display="none"}
