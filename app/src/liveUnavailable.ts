import type { KeyboardStatus } from "./types";

type Link = Pick<KeyboardStatus, "linkMode" | "connected" | "encoderLiveAvailable">;

/**
 * 接続方法だけではなく、実際に利用可能なライブ機能で判断する。
 * @param loaded 本体の設定を読めている (読めたのに項目がないなら、対応前のファームウェア)
 */
export function liveUnavailable(status: Link, loaded: boolean): { text: string; outdated: boolean } {
  if (!loaded) {
    if (status.linkMode === "dongle" && !status.encoderLiveAvailable) {
      return {
        text: "ドングル経由のライブ設定には、右側とドングルの両方に対応ファームウェアが必要です。右側を USB でつないで「USB 接続へ」を押すこともできます。",
        outdated: false,
      };
    }
    if (!status.connected) {
      return { text: "変更するには、右側を Bluetooth か USB で接続してください。", outdated: false };
    }
    if (status.encoderLiveAvailable) {
      return {
        text: "本体の設定を読み込んでいます。表示が変わらないときは、接続し直してください。",
        outdated: false,
      };
    }
  }
  return { text: "変更するには、右側のファームウェアを最新に更新してください。", outdated: true };
}
