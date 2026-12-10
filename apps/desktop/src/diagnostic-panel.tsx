import {useEffect,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {FileText,FolderOpen,RefreshCw} from 'lucide-react';

type Event={timeMs:number;attempt:number;stage:string;kind:string;engine?:string;exitCode?:number|null;elapsedMs?:number;reason?:{code:string;message:string;http_status?:number}|null};
type Report={captureIncomplete:boolean;retention:string;privacy:string;events:Event[]};
const stages:Record<string,string>={unknown:'阶段未知',queue:'等待队列',dependencies:'检查依赖',waiting_extraction:'等待解析',session:'准备会话',extract:'提取视频信息',metadata:'处理视频信息',quality:'选择画质',awaiting_options:'等待下载选项',undo_window:'可撤销等待',prepare_directory:'准备临时目录',download_extract:'重新提取下载资源',download:'下载媒体',merge:'合并 / 后处理',final_file:'检查最终文件',probe:'FFprobe 读取媒体',validate_media:'验证音视频流',description:'保存简介',subtitles:'下载字幕',publish:'发布文件',completed:'完成'};
const kinds:Record<string,string>={stage:'进入阶段',process_start:'启动进程',process_exit:'进程结束',warning:'警告',engine_diagnostic:'引擎诊断',failed:'任务失败',canceled:'取消任务',interrupted:'冷启动发现中断',shutdown:'应用退出',duplicate:'识别为重复任务'};
export function DiagnosticPanel({jobId}:{jobId:string}){
 const [report,setReport]=useState<Report>(),[busy,setBusy]=useState(false),[error,setError]=useState(''),[file,setFile]=useState(''),[all,setAll]=useState(false);
 async function refresh(){setError('');setBusy(true);try{setReport(await invoke<Report>('task_diagnostics',{id:jobId}))}catch{setError('无法读取诊断日志，请稍后刷新。')}finally{setBusy(false)}}
 useEffect(()=>{let live=true;setReport(undefined);setFile('');setAll(false);setError('');invoke<Report>('task_diagnostics',{id:jobId}).then(v=>{if(live)setReport(v)}).catch(()=>{if(live)setError('无法读取诊断日志，请稍后刷新。')});return()=>{live=false}},[jobId]);
 async function exportLog(){if(busy)return;setBusy(true);setError('');try{setFile(await invoke<string>('export_task_diagnostics',{id:jobId}))}catch{setError('日志导出失败，请检查磁盘空间或目录权限后重试。')}finally{setBusy(false)}}
 return <section className="diagnostic-panel" aria-label="诊断日志"><h3><FileText size={18}/>诊断日志</h3><p>记录失败阶段与可确认原因，不包含链接、标题、文件路径或登录凭据。</p>
 <div className="diagnostic-actions"><button disabled={busy} onClick={refresh}><RefreshCw size={14}/>刷新日志</button><button disabled={busy||!report?.events.length} onClick={exportLog}>导出脱敏日志</button><button disabled={busy} onClick={()=>invoke('open_diagnostics_folder').catch(()=>setError('无法打开日志目录。'))}><FolderOpen size={14}/>日志文件夹</button></div>
 {error&&<p role="alert" className="job-error">{error}</p>}{file&&<p role="status" className="break">已导出到应用数据的 logs 文件夹：{file}</p>}
 {!report&&!error&&<p role="status">正在读取诊断记录…</p>}
 {report?.captureIncomplete&&<p className="job-warning" role="alert">应用曾发生日志写入失败，部分记录可能不完整。</p>}
 {report&&!report.events.length&&<p>暂无详细日志。升级前的尝试无法补录；重试后将自动记录。</p>}
 {!!report?.events.length&&<><p className="diagnostic-hint">最近记录在前 · {report.retention}</p><ol className="diagnostic-events">{(all?report.events:report.events.slice(-40)).slice().reverse().map((e,i)=><li key={`${e.timeMs}-${i}`} className={e.kind==='failed'||e.reason?'diagnostic-issue':''}><div><strong>{stages[e.stage]||'阶段未知'}</strong><span>{kinds[e.kind]||'诊断记录'}</span></div><small>{new Date(e.timeMs).toLocaleString()} · 第 {e.attempt} 次尝试{e.engine?` · ${e.engine}`:''}</small>{e.kind==='process_exit'&&<p>退出码：{e.exitCode??'未取得'} · 耗时 {((e.elapsedMs||0)/1000).toFixed(2)} 秒</p>}{e.reason&&<p>{e.reason.http_status!=null&&<b>HTTP {e.reason.http_status} · </b>}{e.reason.message}</p>}</li>)}</ol>{report.events.length>40&&!all&&<button onClick={()=>setAll(true)}>显示全部 {report.events.length} 条</button>}</>}
 </section>
}
