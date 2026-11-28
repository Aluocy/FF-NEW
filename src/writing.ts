export type WritingRules={introRequired:boolean;sender:string;company:string;offices:string;introDetails:string;routesRequired:boolean;routesGuidance:string;clientsRequired:boolean;clients:string;websiteRequired:boolean;website:string;inquiryRequired:boolean;inquiryFields:string;inquiryGuidance:string;signature:string};
export type MailTemplate={name:string;text:string};
export type WritingSetup={template:MailTemplate;rules:WritingRules;requirement:string};
export type Round={number:number;title:string;templateName:string;created:number;locked:boolean;generated:number;failed:number;attempted:number};
export type RoundOverview={currentRound:number;templateName:string;rounds:Round[]};
export type DraftVersion={number:number;status:'done'|'failed';body:string;subject:string;note:string;updated:number};
export const roundLabel=(r:Round)=>'V'+r.number+' · '+r.title;
