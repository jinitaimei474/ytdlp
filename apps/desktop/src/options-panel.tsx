import {useEffect,useRef,useState} from 'react';
import {motion,useReducedMotion} from 'motion/react';
import {X,FolderOpen,Subtitles,FileText,Film,LoaderCircle} from 'lucide-react';
import {open} from '@tauri-apps/plugin-dialog';
import type {Job,Preset,DownloadOptions,Subtitle} from './contracts';

export const qualityPresets:Record<string,string>={sourceBest:'最高可用 · 原始画质',cap2160:'2160p 上限',cap1440:'1440p 上限',cap1080:'1080p 上限',cap720:'720p 上限'};
export function OptionsPanel({job,onClose,onConfirm}:{job:Job;onClose:()=>void;onConfirm:(preset:Preset,options:DownloadOptions,dir:string)=>Promise<void>}){
 const reduced=useReducedMotion();
 const transition={duration:reduced?0:.24,ease:[.16,1,.3,1] as const};
 const [preset,setPreset]=useState<Preset>(job.preset),[tracks,setTracks]=useState<Subtitle[]>([]),[subs,setSubs]=useState(false),[description,setDescription]=useState(false),[dir,setDir]=useState(job.downloadDir||''),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const latest=useRef({busy,onClose});latest.current={busy,onClose};
 const panel=useRef<HTMLElement>(null);const ready=job.status==='awaiting_options';
 useEffect(()=>{if(ready){setTracks(job.options?.subtitles||[]);setSubs(!!job.options?.subtitles.length);setDescription(job.options?.description||false);setPreset(job.preset);setDir(job.downloadDir||'')}},[job.id,ready]);
 useEffect(()=>{panel.current?.querySelector<HTMLElement>('button')?.focus();const key=(e:KeyboardEvent)=>{if(e.key==='Escape'&&!latest.current.busy)latest.current.onClose();if(e.key!=='Tab')return;const nodes=panel.current?.querySelectorAll<HTMLElement>('button:not(:disabled),input:not(:disabled),select:not(:disabled)');if(!nodes?.length)return;const first=nodes[0],last=nodes[nodes.length-1];if(e.shiftKey&&document.activeElement===first){e.preventDefault();last.focus()}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus()}};document.addEventListener('keydown',key);return()=>{document.removeEventListener('keydown',key);}},[]);
 const match=(a:Subtitle,b:Subtitle)=>a.language===b.language&&a.automatic===b.automatic;
 async function chooseDirectory(){try{const d=await open({directory:true,multiple:false,title:'本次下载保存目录'});if(typeof d==='string')setDir(d)}catch(e){setError(String(e))}}
 async function submit(){if(busy)return;if(subs&&!tracks.length){setError('请选择至少一种字幕语言，或关闭下载字幕。');return}setBusy(true);setError('');try{await onConfirm(preset,{description,subtitles:subs?tracks.map(({language,automatic})=>({language,automatic})):[]},dir)}catch(e){setError(String(e))}finally{setBusy(false)}}
 return <motion.div className="overlay" initial={{opacity:0}} animate={{opacity:1}} exit={{opacity:0}} transition={transition}><motion.section ref={panel} role="dialog" aria-modal="true" aria-label="下载选项" className="drawer options-drawer" initial={{x:reduced?0:48}} animate={{x:0}} exit={{x:reduced?0:48}} transition={transition}>
 <button className="close" aria-label="关闭下载选项" disabled={busy} onClick={onClose}><X size={18}/></button><h2>下载选项</h2><p className="page-subtitle">为这一次下载做选择</p><h3>{job.title}</h3>
 {!ready?<div className="option-loading" role="status">{['failed','needs_input','interrupted','canceled'].includes(job.status)?<p>{job.error||'解析已结束，可关闭后重试。'}</p>:<><LoaderCircle className="spin" size={24}/><p>正在读取画质、字幕与简介…</p><small>尚未开始下载视频。关闭面板后可在任务列表继续。</small></>}</div>:<>
 <div className="option-block"><h3><Film size={18}/>视频画质</h3><label className="field">本次画质<select aria-label="本次画质" disabled={busy} value={preset} onChange={e=>setPreset(e.target.value as Preset)}><optgroup label="自动选择">{Object.entries(qualityPresets).map(([v,label])=><option key={v} value={v}>{label}</option>)}</optgroup><optgroup label="该视频实际提供的格式">{job.availableFormats?.map(f=><option key={f.id} value={`format:${f.id}`}>{f.width||'?'} × {f.height||'?'} · {f.fps||'?'} fps · {f.vcodec} · {f.ext.toUpperCase()} [{f.id}]</option>)}</optgroup></select></label><p>保留原始编码，自动搭配音轨。独立音视频合并时使用 MKV。指定格式失效时会提示重新选择。</p></div>
 <div className="option-block"><h3><Subtitles size={18}/>字幕</h3><label className="check"><input type="checkbox" checked={subs} disabled={busy||!job.availableSubtitles?.length} onChange={e=>setSubs(e.target.checked)}/>下载字幕</label>{!job.availableSubtitles?.length?<p>本次解析未发现可用字幕；可能与视频内容或访问权限有关。</p>:subs&&<div className="subtitle-options">{job.availableSubtitles.map(s=><label className="check" key={`${s.language}:${s.automatic}`}><input type="checkbox" disabled={busy} checked={tracks.some(t=>match(t,s))} onChange={e=>setTracks(e.target.checked?[...tracks,s]:tracks.filter(t=>!match(t,s)))}/>{s.name||s.language} · {s.automatic?'自动生成':'网站字幕'}<small>{s.language}</small></label>)}</div>}<p>字幕单独保存在视频旁，保留网站提供的 SRT / VTT 等格式；最多选择 12 条。</p></div>
 <div className="option-block"><h3><FileText size={18}/>视频简介</h3><label className="check"><input type="checkbox" checked={description} disabled={busy} onChange={e=>setDescription(e.target.checked)}/>保存视频简介</label><p>{job.hasDescription===false?'网站未提供简介，启用后会在完成时提示。':'将标题、来源链接和简介保存为同名 UTF-8 文本文件。'}</p></div>
 <div className="option-block"><label className="field">本次保存目录<button disabled={busy} className="option-path" onClick={chooseDirectory}><FolderOpen size={16}/>{dir}</button></label></div>
 {error&&<p role="alert" className="job-error">{error}</p>}<div className="option-footer"><small>设置仅应用于本次任务</small><button className="primary" disabled={busy} onClick={submit}>{busy?'正在加入队列…':'开始下载'}</button></div></>}
 </motion.section></motion.div>
}
