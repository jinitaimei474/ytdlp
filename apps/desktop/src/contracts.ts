export type Preset = 'sourceBest'|'cap2160'|'cap1440'|'cap1080'|'cap720'|`format:${string}`;
export interface Settings { downloadDir:string; preset:Preset; autoCaptureEnabled:boolean; defaultSubtitles?:'off'|'zh'|'en'|'zh,en'; defaultAutoSubtitles?:boolean; defaultDescription?:boolean }
export interface Subtitle {language:string;automatic:boolean;name?:string}
export interface DownloadOptions {description:boolean;subtitles:Subtitle[]}
export interface Job { downloadDir?:string; configure?:boolean; options?:DownloadOptions; availableSubtitles?:Subtitle[]; hasDescription?:boolean; extraFiles?:{path:string;kind:string}[]; warnings?:string[]; authNote?:string; authSite?:string; id:string; sourceUrl:string; preset:Preset; title:string; status:string; thumbnail?:string; source?:string; mediaKey?:string; selection?:{width:number;height:number;fps:number;vcodec:string;acodec:string;container:string;audio:boolean}; progress?:{downloaded_bytes?:number;total_bytes?:number;total_bytes_estimate?:number;speed?:number;eta?:number}; outputPath?:string; error?:string; availableFormats?:{id:string;width:number;height:number;fps:number;vcodec:string;acodec:string;ext:string}[]; attempt:number; createdAt:number }
export interface Snapshot {jobs:Job[];settings:Settings;dataDir:string;engines:Record<string,string>;startup?:string;notice?:{id:string;jobId:string;kind:string;message:string}}

