export const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
export const rows = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];
// 大西配列で記号と重なる M・J・H・B は R・T・G・B の位置に割り当てます。
const onishiRows = ["QLUMJFWRYP", "EIAOHKTNS", "ZXCVBGD"].join("");
export const onishi = [...alphabet].map(key => onishiRows[rows.join("").indexOf(key)]).join("");

export function alternateBinding(binding: string, keys: string) {
  return binding.replace(/^(&(?:kp|(?:mt|lt)\s+\S+)\s+)([A-Z])$/,
    (_, prefix, key) => prefix + keys[alphabet.indexOf(key)]);
}
