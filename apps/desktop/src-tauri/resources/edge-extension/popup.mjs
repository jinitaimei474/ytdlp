const label=document.getElementById('status');
async function refresh(){const v=await chrome.storage.local.get(['connection','lastAttempt']);label.textContent=v.connection||'等待本地应用连接';}
document.getElementById('refresh').onclick=()=>chrome.runtime.sendMessage({type:'refresh'});
document.getElementById('reset').onclick=()=>{if(confirm('请先在流光中解除旧资料配对，再为此 Edge 资料建立新连接。继续？'))chrome.runtime.sendMessage({type:'new-profile'});};
chrome.storage.onChanged.addListener(refresh);refresh();
