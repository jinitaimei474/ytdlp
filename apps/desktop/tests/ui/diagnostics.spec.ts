import {test,expect} from '@playwright/test';
test('task diagnostics show stage and HTTP reason, export only task id',async({page})=>{
 await page.addInitScript(()=>{
  const id='11111111-1111-4111-8111-111111111111';
  const job={id,title:'诊断测试任务',status:'failed',preset:'sourceBest',attempt:2,sourceUrl:'https://example.com/private?token=should-not-export'};
  (window as any).calls=[];
  (window as any).__TAURI_INTERNALS__={invoke:async(cmd:string,args:any)=>{
   (window as any).calls.push({cmd,args});
   if(cmd==='snapshot')return {jobs:[job],settings:{downloadDir:'D:/Videos',preset:'sourceBest',autoCaptureEnabled:false},engines:{},dataDir:'D:/Data'};
   if(cmd==='task_diagnostics')return {captureIncomplete:false,retention:'最多 200 条',privacy:'已脱敏',events:[{timeMs:1796860000000,attempt:2,stage:'download',kind:'process_exit',engine:'yt_dlp',exitCode:1,elapsedMs:1300,reason:{code:'http_error',http_status:474,message:'获取资源时收到 HTTP 错误；仅凭状态码不能确定具体原因。'}}]};
   if(cmd==='export_task_diagnostics')return 'flow-diagnostic-test.json';
   return null;
  },transformCallback:()=>1};
 });
 await page.goto('/');await page.getByRole('button',{name:'详情',exact:true}).click();
 const panel=page.getByRole('region',{name:'诊断日志'});
 await expect(panel.getByText('下载媒体',{exact:true})).toBeVisible();
 await expect(panel).toContainText('HTTP 474');await expect(panel).toContainText('退出码：1');
 await expect(panel).not.toContainText('should-not-export');
 await panel.getByRole('button',{name:'导出脱敏日志'}).click();
 await expect(panel.getByRole('status')).toContainText('flow-diagnostic-test.json');
 const call=await page.evaluate(()=>(window as any).calls.find((c:any)=>c.cmd==='export_task_diagnostics'));
 expect(call.args).toEqual({id:'11111111-1111-4111-8111-111111111111'});
 await panel.getByRole('button',{name:'日志文件夹'}).click();
 await expect.poll(()=>page.evaluate(()=>(window as any).calls.some((c:any)=>c.cmd==='open_diagnostics_folder'))).toBe(true);
 await page.screenshot({path:'../../docs/qa/v034-diagnostics-ui.png'});
});
test('legacy task clearly states detailed diagnostics cannot be backfilled',async({page})=>{
 await page.addInitScript(()=>{(window as any).__TAURI_INTERNALS__={invoke:async(cmd:string)=>cmd==='snapshot'?{jobs:[{id:'old',title:'旧任务',status:'failed',preset:'sourceBest',attempt:1}],settings:{downloadDir:'D:/Videos',preset:'sourceBest'},engines:{}}:cmd==='task_diagnostics'?{captureIncomplete:false,events:[]}:null,transformCallback:()=>1}});
 await page.goto('/');await page.getByRole('button',{name:'详情',exact:true}).click();
 await expect(page.getByText('暂无详细日志。升级前的尝试无法补录；重试后将自动记录。')).toBeVisible();
 await expect(page.getByRole('button',{name:'导出脱敏日志'})).toBeDisabled();
});
