
function send(what){try{window.webkit.messageHandlers.worktree.postMessage(what);return true}catch(e){return false}}
var bridged=!!(window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.worktree);
if(!bridged)document.body.classList.add("plain");
document.addEventListener("click",function(e){var tr=e.target.closest("[data-translate]");if(tr){e.preventDefault();send({translate:tr.dataset.translate});return}
 var a=e.target.closest("[data-email],[data-open],[data-version],[data-go]");if(!a)return;e.preventDefault();
 if(a.dataset.go){var s=document.getElementById(a.dataset.go);if(!s)return;if(s.classList.contains("ref"))land(s);else s.scrollIntoView({behavior:"smooth",block:"start"});return}
 if(a.classList.contains("email")||a.classList.contains("row")){send({email:a.dataset.email});return}
 if(a.classList.contains("version")&&!e.altKey){send({version:a.dataset.version});return}
 if(a.dataset.open)send({open:a.dataset.open});else if(a.dataset.email)send({email:a.dataset.email})});
// From a link to a version of a document to the place of another version of it in the narrative: shown in the middle and lit for a moment.
function land(s){document.querySelectorAll(".ref.lit").forEach(function(x){x.classList.remove("lit")});s.scrollIntoView({behavior:"smooth",block:"center"});void s.offsetWidth;s.classList.add("lit")}
function hopOf(a,n){var h=a.nextElementSibling;if(!h||!h.classList.contains("hop"))return null;var x=h.querySelectorAll("a"),sign=n<0?"‹":"›";for(var i=0;i<x.length;i++)if(x[i].textContent===sign)return x[i];return null}
// A right-click on a link to a file or a version: open it, show its email, mark it as a document of the node (or take
// the mark away), put the attachment in the node's History (or take it out), hide its version on the page of workstreams (or show it again). The app does it and answers.
var waiting={},asked=0,menu=document.getElementById("menu");
window.worktreeReply=function(r){var cb=waiting[r.id];if(cb){delete waiting[r.id];cb(r)}};
function each(attr,value,what){document.querySelectorAll(".ref["+attr+"]").forEach(function(x){if(x.getAttribute(attr)===value)what(x)})}
document.addEventListener("contextmenu",function(e){var a=e.target.closest(".ref.file,.ref.doc,.ref.version");menu.style.display="none";if(!a||!bridged)return;e.preventDefault();
 var d=a.dataset;menu.innerHTML="";var t=document.createElement("small");t.textContent=a.title;menu.appendChild(t);
 function item(label,what){var x=document.createElement("div");x.textContent=label;x.onclick=function(){menu.style.display="none";what()};menu.appendChild(x)}
 function rule(){menu.appendChild(document.createElement("hr"))}
 if(d.open)item("Open",function(){send({open:d.open})});
 if(d.email)item("Show the Email It Came With",function(){send({email:d.email})});
 if(d.version)item("Show Among the Workstreams",function(){send({version:d.version})});
 var back=hopOf(a,-1),on2=hopOf(a,1);if(back||on2){rule();if(back)item("Go to the Earlier Version in the Narrative",function(){back.click()});if(on2)item("Go to the Later Version in the Narrative",function(){on2.click()})}
 if(d.doc!==undefined&&d.open){rule();var on=d.doc!=="1";item(on?"Mark as Document":"Unmark as Document",function(){var id="m"+(++asked);waiting[id]=function(r){if(!r.ok)return;each("data-open",d.open,function(x){if(x.dataset.doc===undefined)return;x.dataset.doc=on?"1":"0";x.classList.toggle("isdoc",on);if(on)x.dataset.dh="0";else{delete x.dataset.dh;x.classList.toggle("hist",x.dataset.arc==="1")}})};send({mark:[d.open],document:on,id:id})})}
 if(d.arc!==undefined&&d.open){if(d.doc===undefined)rule();var old=d.arc!=="1";item(old?"Move to History in Attachments":"Move Back From History in Attachments",function(){var id="a"+(++asked);waiting[id]=function(r){if(!r.ok)return;each("data-open",d.open,function(x){if(x.dataset.arc===undefined)return;x.dataset.arc=old?"1":"0";x.classList.toggle("hist",old||x.dataset.dh==="1")})};send({archive:[d.open],on:old,id:id})})}
 if(d.dh!==undefined&&d.open){if(d.doc===undefined&&d.arc===undefined)rule();var past=d.dh!=="1";item(past?"Move to History in Documents":"Move Back From History in Documents",function(){var id="d"+(++asked);waiting[id]=function(r){if(!r.ok)return;each("data-open",d.open,function(x){if(x.dataset.dh===undefined)return;x.dataset.dh=past?"1":"0";x.classList.toggle("hist",past||x.dataset.arc==="1")})};send({documentHistory:[d.open],on:past,id:id})})}
 if(d.hid!==undefined&&d.version){if(d.doc===undefined&&d.arc===undefined&&d.dh===undefined||!d.open)rule();var hide=d.hid!=="1";item(hide?"Hide on the Workstreams Canvas":"Show Again on the Workstreams Canvas",function(){var id="h"+(++asked);waiting[id]=function(r){if(!r.ok)return;each("data-version",d.version,function(x){if(x.dataset.hid===undefined)return;x.dataset.hid=hide?"1":"0";x.classList.toggle("off",hide)})};send({hide:[d.version],on:hide,id:id})})}
 menu.style.display="block";menu.style.left=Math.min(e.clientX,innerWidth-menu.offsetWidth-8)+"px";menu.style.top=Math.min(e.clientY,innerHeight-menu.offsetHeight-8)+"px"});
document.addEventListener("click",function(){menu.style.display="none"});document.addEventListener("keydown",function(e){if(e.key==="Escape")menu.style.display="none"});
document.querySelector("main").addEventListener("scroll",function(){menu.style.display="none"});
// The narrative in the reader's language: both are in the page; the app is told the choice and gives it back in the address.
function setLang(l,tell){if(!document.querySelector('#lang [data-set="'+l+'"]'))return;document.body.dataset.lang=l;document.querySelectorAll("#lang button").forEach(function(b){b.classList.toggle("on",b.dataset.set===l)});if(tell)send({language:l})}
(function(){var w=location.hash.match(/[#&]lang=([a-z]{2})/);setLang(w?w[1]:document.body.dataset.lang,false);document.querySelectorAll("#lang button").forEach(function(b){b.onclick=function(){setLang(b.dataset.set,true)}})})();
// In a file carried away: light or dark at the reader's choice (the page in the app follows the app). Without a
// choice it follows the reader's system; the choice is kept by the browser for this file where it allows it.
(function(){var b=document.getElementById("theme");if(!b)return;var root=document.documentElement,kept=null;try{kept=localStorage.getItem("narrative-theme")}catch(e){}
 function dark(){var t=root.dataset.theme;return t?t==="dark":!!(window.matchMedia&&matchMedia("(prefers-color-scheme:dark)").matches)}
 function show(){b.textContent=dark()?"☀ Light":"☾ Dark";b.title=dark()?"Show the page light":"Show the page dark"}
 if(kept==="dark"||kept==="light")root.dataset.theme=kept;show();
 b.onclick=function(){var next=dark()?"light":"dark";root.dataset.theme=next;try{localStorage.setItem("narrative-theme",next)}catch(e){}show()}})();
// The list of chapters: closed or open, and as wide as the user drags it; the app is told, and gives it back in the address.
var fold=document.getElementById("fold"),grip=document.getElementById("grip"),wide=250;
function navNow(tell){document.documentElement.style.setProperty("--nav",wide+"px");if(fold){var shut=document.body.classList.contains("closed");fold.textContent=shut?"›":"‹";fold.title=shut?"Show the list of chapters":"Hide the list of chapters"}if(tell)send({nav:{width:wide,closed:document.body.classList.contains("closed")}})}
(function(){var w=location.hash.match(/[#&]nav=(\d+)/);if(w)wide=Math.max(160,Math.min(600,Number(w[1])));if(/[#&]closed=1/.test(location.hash))document.body.classList.add("closed");navNow(false)})();
if(fold)fold.onclick=function(){document.body.classList.toggle("closed");navNow(true)};
if(grip){grip.onmousedown=function(e){e.preventDefault();document.body.classList.add("drag");
 function move(ev){wide=Math.max(160,Math.min(Math.min(600,innerWidth-320),ev.clientX));navNow(false)}
 function up(){document.removeEventListener("mousemove",move);document.removeEventListener("mouseup",up);document.body.classList.remove("drag");navNow(true)}
 document.addEventListener("mousemove",move);document.addEventListener("mouseup",up)};
 grip.ondblclick=function(){document.body.classList.add("closed");navNow(true)}}
var m=location.hash.match(/[#&]c=([a-z0-9-]+)/);if(m){var s0=document.getElementById("c-"+m[1]);if(s0)s0.scrollIntoView()}
