// 精密モード (指定レイヤーが有効な間だけカーソルを遅くする) と動き出しの速さの、画面側の判定。
// 本体のレイヤー指定は「レイヤー id のビットマスク」(bit n = レイヤー id n) で、
// id は ZMK Studio の id (KeymapLayer.studioId。Studio 未接続のときだけ並び順の番号) と同じです。

/** 精密モードの倍率 (パーセント) の範囲と刻み */
export const PRECISION_PERCENT_MIN = 10;
export const PRECISION_PERCENT_MAX = 100;
export const PRECISION_PERCENT_STEP = 5;

/** マスクに入れられる最大のレイヤー id (u32 の最上位ビット) */
export const PRECISION_MAX_LAYER_ID = 31;

/** 動き出しの速さ: 待機中のセンサー確認間隔の上限 (ms)。添字が本体へ送る符号 */
export const IDLE_CAP_MS = [500, 100, 40, 20] as const;

export interface PrecisionContext {
  /** オートマウスのレイヤー id (ボールを動かすと有効になる) */
  automouseLayer: number;
  /** ボール・スクロールの発動レイヤー id */
  scrollLayers: number[];
  /** ジェスチャーごとの発動レイヤー id */
  gestureLayers: number[][];
}

export interface PrecisionBlock {
  /** 画面に出す一言 */
  short: string;
  /** 詳しい理由 (ツールチップ) */
  detail: string;
}

/** 精密モードに選べないレイヤーなら理由を返す。選べるなら null */
export function precisionBlockReason(layerId: number, ctx: PrecisionContext): PrecisionBlock | null {
  if (!Number.isInteger(layerId) || layerId < 0 || layerId > PRECISION_MAX_LAYER_ID) {
    return { short: "対象外", detail: "本体のマスクに入らないレイヤー番号です" };
  }
  if (layerId === 0) {
    return { short: "常に有効", detail: "レイヤー 0 は常に有効なため、精密モードに指定できません" };
  }
  if (layerId === ctx.automouseLayer) {
    return {
      short: "オートマウス",
      detail: "オートマウスのレイヤーはボールを動かすと有効になるため、常に精密モードになってしまいます",
    };
  }
  if (ctx.scrollLayers.includes(layerId)) {
    return {
      short: "スクロール",
      detail: "スクロールレイヤーの間はカーソルの倍率処理が通らないため、設定しても反映されません",
    };
  }
  if (ctx.gestureLayers.some((layers) => layers.includes(layerId))) {
    return {
      short: "ジェスチャー",
      detail: "ジェスチャーのレイヤーの間はカーソルの倍率処理が通らないため、設定しても反映されません",
    };
  }
  return null;
}

/** ビットマスクを、昇順のレイヤー id の一覧にする */
export function maskToLayerIds(mask: number): number[] {
  const ids: number[] = [];
  for (let id = 0; id <= PRECISION_MAX_LAYER_ID; id++) {
    if (((mask >>> id) & 1) === 1) ids.push(id);
  }
  return ids;
}

/** レイヤー id の一覧をビットマスク (符号なし 32 ビット) にする。範囲外の id は無視する */
export function layerIdsToMask(ids: readonly number[]): number {
  let mask = 0;
  for (const id of ids) {
    if (Number.isInteger(id) && id >= 0 && id <= PRECISION_MAX_LAYER_ID) {
      mask = (mask | (1 << id)) >>> 0;
    }
  }
  return mask;
}

/** 選べないレイヤー (あとからスクロール等に指定されたものを含む) をマスクから外す */
export function sanitizePrecisionMask(mask: number, ctx: PrecisionContext): number {
  return layerIdsToMask(maskToLayerIds(mask).filter((id) => precisionBlockReason(id, ctx) === null));
}

/** マスクのレイヤー id を 1 つ入れ替える。選べないレイヤーは入れ替えず、現在のマスクをそのまま返す */
export function togglePrecisionLayer(mask: number, layerId: number, ctx: PrecisionContext): number {
  if (precisionBlockReason(layerId, ctx) !== null) return sanitizePrecisionMask(mask, ctx);
  const bit = (1 << layerId) >>> 0;
  return sanitizePrecisionMask(((mask & bit) !== 0 ? mask & ~bit : mask | bit) >>> 0, ctx);
}
