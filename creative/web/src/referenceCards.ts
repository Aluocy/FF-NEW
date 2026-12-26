export const cardKinds = { character: '人物卡', prop: '道具卡', costume: '服装卡' } as const;
export const viewLabels = {
  front: '正面', side: '侧面', back: '背面', turnaround: '正侧背合图', look_sheet: '四区定妆板',
  face: '面部特写', body_detail: '身体局部', detail: '细节特写', overview: '全貌', state: '状态变化',
} as const;
export type CardKind = keyof typeof cardKinds;
export type CardView = keyof typeof viewLabels;
export type CardImage = { assetId: string; view: CardView; note: string };
export type ReferenceCard = { id: string; seriesId: string; revision: number; kind: CardKind; title: string; note: string; images: CardImage[] };
export const cardViews: Record<CardKind, CardView[]> = {
  character: ['front','side','back','turnaround','look_sheet','face','body_detail','detail'],
  prop: ['overview','front','side','back','detail','state'],
  costume: ['overview','front','side','back','detail','state'],
};
