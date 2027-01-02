[[English](README.md)]

# RCQR
QRコードを、色でより高信頼に。通常のQRコードと完全に互換です。

<img src="docs/example.svg" alt="https://nercone.dev/ を格納したRCQR" width="256">

## 概要
RCQRは、通常のQRコードの背後に、同じQRコードを反転させた3枚の半透明の色付きレイヤーを重ねたものです。

| レイヤー | 反転 | 原色が見える角 |
|---|---|---|
| 赤 | 左右 | 左下 |
| 緑 | 180度回転 | 左上 |
| 青 | 上下 | 右上 |

- **通常のQRコードリーダー**は、前面のQRコードをそのまま読みます。レイヤーは、前面との明るさの差が十分に残る色にします。
- **RCQRリーダー**は、位置検出パターンのある3つの角に現れるレイヤーの原色から、データ部分の色がどのレイヤーの組み合わせかを復元します。これにより各モジュールの値を最大4か所から読み、照合して損傷を復元します。

例えば、面積の9%を無作為に汚したバージョン5-Mのシンボルは、前面だけでは約1%しか読めませんが、RCQRとしては84〜100%を読めます(条件は[仕様書の8.3節](spec/v1.ja.md#83-損傷への耐性))。

構造、色、読み取りの規則などの詳細な仕様は[spec/v1.ja.md](spec/v1.ja.md)を参照してください。

## 使い方

```
rcqr generate 'https://nercone.dev/' -o code.svg
rcqr read photo.png
rcqr read --all sheet.png
```

```python
from rcqr import RCQR, Raster

svg = RCQR.from_text("https://nercone.dev/").to_svg()
with open("photo.png", "rb") as file:
    print(RCQR.read(Raster.from_png(file.read())).text)
```

画像内の複数のコードを読むには `RCQR.read_all(raster)` を使います。同じ内容でも場所が違えば別々の結果になります。カメラのように続けて届く画像では、`RCQRTracker` でコードを追尾できます。アプリでは、カメラを向けている間、見えているコードの一覧が映像上の番号とともに表示されます。

## 実装
Python(`rcqr` パッケージ)とRust(`rcqr` クレート)の2つの実装が `src` にあり、どちらも同じライブラリインターフェースとコマンドラインツールを備えています。詳しくは[docs/implementations.md](docs/implementations.md)(英語)を参照してください。Rust実装の計算には[Mibri](https://github.com/nercone-dev/mibri)を使っており、C言語からも利用できます。

## アプリ
iOS(`apps/ios`)とAndroid(`apps/android`)向けのアプリがあります。好きな配色でRCQRを作り、カメラや既存の画像から読み取れます。ネットワークは使用しません。詳しくは[docs/applications.md](docs/applications.md)(英語)を参照してください。

## ライセンス
このリポジトリのソースコードとライブラリは、MITライセンスのもとで自由に利用できます。

RCQR仕様そのものを利用するソフトウェアや、生成したRCQRには、帰属表示は不要です。

QRコードは株式会社デンソーウェーブの登録商標です。
