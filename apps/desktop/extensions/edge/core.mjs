export const sites={bilibili:'bilibili.com',youtube:'youtube.com',pornhub:'pornhub.com',douyin:'douyin.com'};
export const belongsTo=(domain,root)=>domain===root||domain.endsWith('.'+root);
export function scopedCookies(site,list,now=Date.now()/1000){
 const root=sites[site];if(!root)throw Error('未知网站');
 return list.filter(c=>belongsTo(c.domain.replace(/^\./,''),root)&&!c.partitionKey&&(!c.expirationDate||c.expirationDate>now)).map(c=>({domain:c.domain,name:c.name,value:c.value,path:c.path,secure:c.secure,httpOnly:c.httpOnly,hostOnly:c.hostOnly,expirationDate:c.expirationDate??null}));
}
