/*
 * ペアリングの鍵共有(P-256 ECDH)。計算に時間がかかるので専用のスレッドで行う。
 * 途中で割り込む攻撃者(中間者)は検出できない。ペアリング中だけ送信出力を下げて危険を減らす。
 */
#pragma once

#include "rf_proto.h"

/* 鍵の対を作り、できたら ready(公開鍵)を呼ぶ */
void rf_pair_begin(void (*ready)(const uint8_t pub[RF_PUB_LEN]));
/* 相手の公開鍵を渡す。割り込みから呼べる。計算が終わると kek を呼ぶ(不正な鍵なら呼ばない) */
void rf_pair_peer(const uint8_t peer[RF_PUB_LEN], bool peer_is_ptx,
                  void (*kek)(const uint8_t kek[RF_KEY_LEN]));
