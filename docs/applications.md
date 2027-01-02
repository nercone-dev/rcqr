# Applications

RCQR has applications for iOS and Android. Both do the same:

- **Create** a code from a text or link, in one of the palettes of RCQR or in colors of your own, and choose the error correction level. Save it, add it to your photos, or share it as a PNG or SVG image.
- **Scan** RCQRs and ordinary QR codes with the camera, or in an image that you choose from your photos or files. What the camera sees is shown while you point it: an outline around each code, and a list with what they say. Nothing opens by itself. Tap a code in the list or in the picture to see its details, then go back to review another one. With several codes, the numbers in the picture are those in the list. In an image, a single code opens directly. The result tells how many modules were restored. A link is opened only when you press the button for it.
- **Saved** codes and palettes stay until you delete them.

While you put colors together, the palette editor tells whether ordinary QR code readers can be expected to read them, or whether some of them cannot ([section 4 of the specification](../spec/v1.md)).

## Scanning with Camera Control (iOS)

RCQR can be opened with the Camera Control of an iPhone that has one: choose it in the settings of the system, under Camera > Camera Control. Open RCQR once and allow it to use the camera before. The control *Scan* can also be added to Control Center, the Lock Screen and the Action button.

While the device is locked, RCQR shows what it reads, and asks you to unlock the device when you choose a code. In the application, pressing Camera Control or a volume button opens what is in sight, and sliding on Camera Control makes the picture larger.

## What the applications do with your data

- Everything is computed on the device. The applications do not use the network.
- Only what you save is stored, on the device. If you have the system back up your device, it is a part of the backup; on Android only if the backup is encrypted so that nobody but you can read it. Pictures of the camera and texts that you did not save are not kept. An image that you share from Android is in the cache of the application for the other one to read, and is deleted when you next open RCQR or share something, once it is an hour old.
- The camera is asked for when you press the button to use it. Images can be read without it.
- An image that you choose is the only one the application sees.

## Requirements

| | iOS | Android |
|---|---|---|
| System | iOS or iPadOS 18 or later | Android 8.0 (API level 26) or later |
| To build | Xcode 27 or later | JDK 21 or later, Android SDK with platform 37.1, NDK 30.0.16248370 |
| Both | Rust 1.98 or later with the targets below | |

## Installing

The [releases](https://github.com/nercone-dev/rcqr/releases) after 0.2.0 have the applications:

- Android: `rcqr-vVERSION.apk`.
- iOS: `rcqr-vVERSION-unsigned.ipa` is not signed, and iOS does not install it as it is. Sign it with a certificate of your own, or build the application as below. If there is a `rcqr-vVERSION.ipa`, it is signed, but only for the devices its provisioning profile names.

## Building

The Rust library is built along with each application. Both show the licenses of the crates in it; after dependencies have changed, collect them anew with `python3 apps/acknowledgements.py`. Their texts come from `apps/strings.json`; after changing them, run `python3 apps/strings.py`.

### iOS

```
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
open apps/ios/RCQR.xcodeproj
```

Choose your team under Signing & Capabilities to run it on a device. The tests run in a simulator:

```
xcodebuild test -project apps/ios/RCQR.xcodeproj -scheme RCQR -destination 'platform=iOS Simulator,name=iPhone 17'
```

### Android

```
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cd apps/android
./gradlew :app:assembleDebug
./gradlew :app:testDebugUnitTest :app:connectedDebugAndroidTest
```

`-Prcqr.abis=arm64-v8a` builds the library for one kind of processor only, which is faster.
