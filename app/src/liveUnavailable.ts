import type { KeyboardStatus } from "./types";

type Link = Pick<KeyboardStatus, "linkMode" | "connected" | "encoderLiveAvailable">;

/**
 * 本体の設定をアプリから変えられない理由。2.4GHz の間は Bluetooth が止まるため、
 * 最新のファームウェアでも読み書きできない。古いと判断するのは、接続できているときだけ。
 * @param loaded 本体の設定を読めている (読めたのに項目がないなら、対応前のファームウェア)
 */
export function liveUnavailable(status: Link, loaded: boolean): { text: string; outdated: boolean } {
  if (!loaded) {
    if (status.linkMode === "dongle") {
      return {
        text: "2.4GHz ドングルで使っている間は、本体の設定を変更できません。右側を USB でつないで「USB 接続へ」を押すか、Bluetooth に切り替えてください。",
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
