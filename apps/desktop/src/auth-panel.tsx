import {useEffect,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {ShieldCheck,RefreshCw,FolderOpen} from 'lucide-react';
type Site={site:string;enabled:boolean;hasSession:boolean;synced:number;verified:number;state:string};
type Status={connected:boolean;sites:Site[]};
const names:Record<string,string>={bilibili:'Bilibili',youtube:'YouTube',pornhub:'Pornhub',douyin:'抖音'};
const labels:Record<string,string>={none:'未发现会话',detected:'已同步 · 待核验',verified:'已验证登录',signed_out:'网站返回未登录',blocked:'核验受阻',unverified:'会话已同步 · 登录未验证',disabled:'已停用',stale:'会话过久未同步',expired:'会话已过期'};
const stamp=(n:number)=>n?new Date(n*1000).toLocaleString():'尚无记录';
export function AuthPanel(){
 const [data,setData]=useState<Status>(),[busy,setBusy]=useState(''),[error,setError]=useState('');
 const refresh=()=>invoke<Status>('auth_status').then(v=>{if(v)setData(v)}).catch(e=>setError(String(e)));
 useEffect(()=>{refresh();const timer=setInterval(refresh,1500);return()=>clearInterval(timer)},[]);
 async function act(site:string,action:string){if(busy)return;setBusy(site);setError('');try{if(action==='verify')await invoke('auth_verify',{site});else await invoke('auth_control',{site,action});await refresh()}catch(e){setError(String(e))}finally{setBusy('')}}
 const sites=data?.sites||Object.keys(names).map(site=>({site,enabled:true,hasSession:false,synced:0,verified:0,state:'none'}));
 return <section className="auth-panel" aria-label="Edge 网站会话"><div className="auth-heading"><div><h2><ShieldCheck size={21}/>网站登录</h2><p>通过 Edge 扩展自动同步这四个网站的会话。</p></div><span className="badge">{data?.connected?'Edge 已连接':'等待 Edge 扩展'}</span></div>
 <p>存在会话不代表登录有效或拥有会员权限。</p>
 {error&&<div className="error" role="alert">{error}</div>}
 <div className="auth-grid">{sites.map(s=><article className="auth-site" key={s.site}><div className="auth-heading"><strong>{names[s.site]}</strong><span className={`status ${s.state==='verified'?'completed':''}`}>{labels[s.state]||'状态未知'}</span></div><p>同步：{stamp(s.synced)}<br/>核验：{stamp(s.verified)}</p>{s.site==='douyin'&&<p>抖音会话可用于下载；当前无法可靠核验账号登录状态。</p>}<div className="auth-actions"><button aria-label={`${names[s.site]} 立即同步`} disabled={!!busy||!s.enabled} onClick={()=>act(s.site,'refresh')}><RefreshCw size={14}/>同步</button><button aria-label={`${names[s.site]} 核验登录`} disabled={!!busy||!s.hasSession||!s.enabled} onClick={()=>act(s.site,'verify')}>{busy===s.site?'处理中…':'核验'}</button><button aria-label={`${names[s.site]} ${s.enabled?'停用':'启用'}`} disabled={!!busy} onClick={()=>act(s.site,s.enabled?'disable':'enable')}>{s.enabled?'停用':'启用'}</button><button aria-label={`${names[s.site]} 清除会话`} disabled={!!busy||!s.hasSession} onClick={()=>act(s.site,'clear')}>清除</button></div></article>)}</div>
 <details className="auth-help"><summary>首次连接 Edge · 只需设置一次</summary><ol><li>点击下面按钮，打开随安装包提供的扩展文件夹。</li><li>在 Edge 地址栏打开 <code>edge://extensions</code>，开启“开发人员模式”。</li><li>选择“加载解压缩的扩展”，选择刚打开的 <code>edge-extension</code> 文件夹。</li><li>使用平时的 Edge 资料登录所需网站；扩展自动同步，保持 Edge 运行可及时更新。</li></ol><button onClick={()=>invoke('auth_open_extension').catch(e=>setError(String(e)))}><FolderOpen size={16}/>打开扩展文件夹</button><p>扩展只申请这四站的 Cookie 权限，不读取密码或浏览历史。会话在本机用 Windows 用户密钥加密保存。停用或清除会取消该站活动下载，并停止接收会话；重新启用后恢复同步。</p><button className="danger" disabled={!!busy} onClick={()=>{if(confirm('解除 Edge 配对、清除四站本地会话并取消相关活动下载？重新连接需在扩展中点击重新配对。'))act('all','unpair')}}>解除配对并清除所有会话</button></details>
 <details className="auth-help"><summary>支持哪些视频网站？</summary><p>内置 yt-dlp 支持 YouTube、Bilibili、抖音、Pornhub、Vimeo、Dailymotion、TikTok、Twitch、X、Instagram、Facebook、Reddit、Niconico、优酷、爱奇艺、腾讯视频等站点的部分内容。站点支持不等于每条视频可下载，会员、地区、DRM 与站点变化仍可能限制下载。</p><p>本版本登录同步仅覆盖上述四站。完整引擎清单与实际验证情况见交付目录中的《支持站点清单》。</p></details></section>
}
