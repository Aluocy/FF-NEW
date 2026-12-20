export const mailDesigns = {
  rose:{label:'复古信笺', surface:'#fcf4f4', ink:'#392533', muted:'#685165', accent:'#833b61', line:'#e1c6d7'},
  green:{label:'品牌简报',surface:'#eff6f1', ink:'#203a32', muted:'#4b665a', accent:'#285d4b', line:'#c3d9ce'},
  navy:{label:'航线卡片',surface:'#f0f4f8', ink:'#223244', muted:'#536277', accent:'#334c72', line:'#cbd9e7'},
} as const;

export type MailDesign = keyof typeof mailDesigns;
export type MailDraft = {
  subject:string; body:string; brand:string; preheader:string; label:string; url:string;
  secondaryLabel:string; secondaryUrl:string; cards:{title:string;text:string}[];
};
export const blankMail = ():MailDraft => ({subject:'',body:'',brand:'CHIMON',preheader:'',label:'',url:'',secondaryLabel:'',secondaryUrl:'',cards:[]});

const escape = (text:string) => text.replace(/[&<>"']/g, char=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]!));
const lines = (text:string) => escape(text.trim()).replace(/\r?\n/g,'<br>');
export function mailLink(value:string):string {
  if(!value.trim())return '';
  try{
    const parsed=new URL(value.trim());
    if(parsed.protocol!=='https:'||parsed.username||parsed.password)return '';
    return parsed.href;
  }catch{return '';}
}

export function renderMail(draft:MailDraft, design:MailDesign){
  const c=mailDesigns[design], primary=mailLink(draft.url), secondary=mailLink(draft.secondaryUrl);
  const body=draft.body.trim().split(/\r?\n[\t ]*\r?\n/).filter(Boolean)
    .map(paragraph=>`<p dir="auto" style="margin:0 0 16px;font-size:16px;line-height:1.65;">${lines(paragraph)}</p>`).join('');
  const cards=draft.cards.filter(card=>card.title.trim()||card.text.trim()).map(card=>
    `<tr><td style="padding:0 0 12px;"><table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:${c.surface};border:1px solid ${c.line};border-radius:8px;"><tr><td style="padding:15px 16px;"><strong dir="auto" style="font-size:16px;color:${c.accent};">${escape(card.title.trim())}</strong><div dir="auto" style="font-size:14px;line-height:1.55;color:${c.ink};">${lines(card.text)}</div></td></tr></table></td></tr>`).join('');
  const link=(url:string,label:string)=>`<a href="${escape(url)}" target="_blank" rel="noopener noreferrer" style="color:${c.accent};text-decoration:underline;font-weight:bold;">${escape(label.trim())}</a>`;
  const button=primary&&draft.label.trim()? `<table role="presentation" cellspacing="0" cellpadding="0"><tr><td bgcolor="${c.accent}" style="border-radius:6px;"><a href="${escape(primary)}" target="_blank" rel="noopener noreferrer" style="display:inline-block;padding:12px 20px;color:#ffffff;text-decoration:none;font-size:15px;font-weight:bold;border:1px solid ${c.accent};border-radius:6px;">${escape(draft.label.trim())}</a></td></tr></table>`:'';
  const linkLine=secondary&&draft.secondaryLabel.trim()?`<p style="font-size:14px;margin:14px 0 0;">${link(secondary,draft.secondaryLabel)}</p>`:'';
  const preheader=draft.preheader.trim()?`<span style="display:none;font-size:1px;max-height:0;opacity:0;overflow:hidden;">${escape(draft.preheader.trim())}</span>`:'';
  const fragment = `${preheader}<table role="presentation" width="100%" cellspacing="0" cellpadding="0" style="background:${c.surface};font-family:Arial,'Microsoft YaHei',sans-serif;color:${c.ink};">
  <tr><td align="center" style="padding:24px 10px;"><table role="presentation" width="100%" cellspacing="0" cellpadding="0" style="max-width:620px;background:#ffffff;border:1px solid ${c.line};border-radius:10px;overflow:hidden;">
  <tr><td dir="auto" bgcolor="${c.accent}" style="padding:16px 24px;color:#ffffff;font-weight:bold;letter-spacing:1px;">${escape(draft.brand.trim()||'CHIMON')}</td></tr>
  <tr><td style="padding:24px;"><h1 dir="auto" style="margin:0 0 16px;font-size:24px;line-height:1.26;color:${c.ink};">${escape(draft.subject.trim())}</h1>${body}${cards?`<table role="presentation" width="100%" cellspacing="0" cellpadding="0">${cards}</table>`:''}${button}${linkLine}</td></tr>
  <tr><td dir="auto" style="padding:12px 24px;border-top:1px solid ${c.line};font-size:12px;color:${c.muted};">${escape(draft.brand.trim()||'CHIMON')}</td></tr>
  </table></td></tr></table>`;
  const html=`<!doctype html><html><head><meta charset="UTF-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${escape(draft.subject.trim())}</title></head><body style="margin:0;">${fragment}</body></html>`;
  const plain=[draft.subject.trim(),draft.body.trim(),...draft.cards.map(card=>[card.title.trim(),card.text.trim()].filter(Boolean).join('\n')),primary&&draft.label.trim()?`${draft.label.trim()}: ${primary}`:'',secondary&&draft.secondaryLabel.trim()?`${draft.secondaryLabel.trim()}: ${secondary}`:''].filter(Boolean).join('\n\n');
  return { html, fragment, plain };
}
