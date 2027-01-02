# The applications

What `apps/ios` and `apps/android` have in common, and where they differ on purpose. A change to one of them is a change to both, unless it is in the list of differences.

## Texts

`apps/strings.json` is the only source of texts. `python3 apps/strings.py` writes the files of both applications from it, and `--check`, which CI runs, fails if they differ from it or if an application does not use one of its texts. A text for one of them only says so (`"only"`).

- iOS takes the English text as the key, as is usual there, so the code shows what is on the screen. Android takes the id.
- A code is a *code* (コード), not a symbol. Its colors together are a *palette* (配色); the picture chosen for reading is an *image* (画像), whether it is a photo or a file.

## Screens

| Screen | Both |
|---|---|
| Create | In this order: text with a button to clear it, preview, on Android the actions, palettes, who can read the code if not everybody can, error correction with a sentence about the chosen level. In wide windows the preview is beside the rest |
| Palettes | Dark, Light, Vivid, those of the user, *Other* for the colors of a saved code that are none of these, *New*. Below them a button to edit the chosen palette or a copy of it |
| Thumbnail of a palette | On the background, the layers over each other at half opacity where a code shows them (green top left, blue to its right, red below), and the front in the lower right |
| Palette editor | A form with a preview that stays in sight: above it, or beside it in low windows. It has the text that is being made. Then who can read it, the name, the colors of code and background, the layers with an explanation. Each row has the name, the hexadecimal value and the color, and opens the color picker, above which the preview can be seen. Leaving with changes asks first |
| Scan | An explanation before the camera is asked for. The picture with outlines around the codes, and below it a hint while there is none, or else a list of the codes in sight with what they say. It changes with the picture, and nothing opens by itself: a code opens when its row or its outline is tapped. Photos and files as other sources |
| Result | When several codes were read, a numbered list with previews before the details. What it is (RCQR or QR code) with the number of restored modules, the text, for a link the button to open it with the server that it leads to, then copy, share, save, use in Create |
| Saved | The newest first, with a preview, the text, the date and the level. Licenses are reached from here |

Behaviour that is the same:

- While a code is in sight, every frame of the camera is read, so that outlines do not lag behind (`RCQRTracker`, [design.md](design.md#symbols-are-followed-from-image-to-image)). While there is none, a frame is read at most every 60 ms. It was every 80 ms always before, and outlines moved in steps. The camera stops while a result, a picker or another screen is in front, and the last picture stays behind the result.
- The frames that are read have 1920 x 1080 pixels, the same as the picture on the screen. They had 1280 x 720, with which a code had to be a third nearer. On iOS, a camera that cannot do that gives 1280 x 720.
- An outline is gone 0.15 seconds after its code was seen last, as it would be in the wrong place. The code stays in the list for 2 seconds, so that the list does not change whenever a frame is blurred. Codes that were in sight when the camera stopped get 3 seconds to be seen again.
- The list grows upwards: the first code is at the bottom, and stays where it is when others come. If it moved, somebody who is about to tap it would open the code that took its place. The numbers are those in the picture.
- A code that comes in sight is felt once, and read out by screen readers. Opening it is not felt again.
- A result has all codes that were in the list, so that one can go back from the details to the others.
- Characters that nobody sees or that reorder others are written out (`\u{202E}`) wherever a text of unknown origin is shown: those with the Unicode property `Default_Ignorable_Code_Point`, controls, marks of direction, U+2028, U+2029, U+2800 and U+FFF9 to U+FFFB. Joiners and variation selectors are not, as emoji, names and some scripts need them. Only complete `http` and `https` links without any of these, and without escapes in the name of the server, can be opened, and the server is shown in ASCII, as letters of other scripts can look like Latin ones.
- *Save* keeps the same code (text, palette, level) only once, and the button says *Saved* then. From a result, it takes the palette chosen in Create and the level of the code that was read.
- Images are read with up to 32 million pixels. Where they are transparent they are taken for white, and for black if there is no code then. The image stays behind the result, with an outline. Reading can be cancelled, and leaving the screen does so. Files of more than 128 MiB are refused, as some sources never end. Only one image is read at a time: what was given up cannot be interrupted everywhere, and two at once take more memory than was reckoned with.
- Nothing saved has the ID of something else. A list that shows two such elements ends the Android application, and it would do so at every start; on iOS, deleting one would delete both. So what changes the library sees to it, not the screens: undoing a deletion adds nothing that has come back meanwhile, and two with the same ID in a file get new ones.
- A palette without a name gets the usual one. Several can have the same colors; the one that was chosen or saved last is the chosen one.
- What is saved, and what happens if that file cannot be read, is in [design.md](design.md#applications).

- Reading takes up to 28 bytes of memory per pixel ([design.md](design.md#what-is-hard-to-see-is-looked-for-in-other-views-of-the-image)). On Android, the limit for images follows from the free memory (`PhotoReader`), so change both together.
- The image or the last picture of the camera is behind the result. Each outline has a white edge. Numbers match the list of readings to their positions, including copies with the same data. Selecting one highlights its outline. Returning to the list keeps the same picture and results.
- Failures of saving stay until they were read; successes are shown for a moment.
- The picture of the camera can be made larger with two fingers, and a tap focuses.
- Both platforms have the same table of links in their tests (`TextTests.swift`, `LinkTest.kt`).

## Camera Control (iOS)

Camera Control, the Action button, Control Center and the Lock Screen can open the camera of the application. The system offers it for Camera Control only if the application [adopts LockedCameraCapture](https://developer.apple.com/documentation/avfoundation/enhancing-your-app-experience-with-the-camera-control). That takes:

| | |
|---|---|
| `ScanIntent` | A `CameraCaptureIntent`, which has to be a part of the application and of both extensions |
| `Controls` | The widget extension with the control that runs the intent |
| `Capture` | The capture extension, which the system opens in the place of the application while the device is locked |

- The capture extension shows the same view as the application (`LiveView`), and uses files of it: `membershipExceptions` in `project.pbxproj` has their list. It can store nothing and reach no network. What is done with a code happens in the application, to which the codes go in a `CodeHandoff` once the device is unlocked.
- The system ends a capture extension that does not listen to the buttons of the camera (`onCameraCaptureEvent`). Pressing one opens what is in sight, and gives a warning that can be felt if there is nothing.
- The system also ends one that listens to them only while the camera runs ([Apple's documentation](https://developer.apple.com/documentation/lockedcameracapture) asks for it without an exception), so they count while it starts or fails, too.
- Of several windows (iPad), the one that is used shows the camera and what the extension read.
- If the camera is asked for while the palette editor is open, it waits until that is closed, as changes would be lost.
- Both extensions need the library and the texts of the application only as far as they use them. The target `RustLibrary` builds the library once for the application and the capture extension.
- The camera starts when the view of the capture extension appears. `scenePhase` is always `background` there ([as others found, too](https://github.com/JuniperPhoton/LockedCameraCaptureExtensionDemo)), and waiting for `active` left the screen black.
- This cannot be tried in a simulator, which has neither a camera nor the button.

The camera used to focus on near things only (`autoFocusRangeRestriction`), which is faster for a code in the hand, but leaves one across a room blurred. It may focus on everything now.

## Testing and releasing

The applications are a part of `test.yml` and `release.yml`, like everything else here. There is no workflow of their own: a release would then not wait for their tests, nor have the APK.

- [nercone-dev/workflows](https://github.com/nercone-dev/workflows) builds, tests, signs and releases both applications, and tests the C interface with `test-ffi`. The Build writes the version of the release into `app/build.gradle.kts` and `project.pbxproj`. Only the job `texts`, for `apps/strings.json`, is in `test.yml` itself.
- Android: a release needs the secrets `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD` and `ANDROID_KEY_PASSWORD`, and the variable `ANDROID_KEY_ALIAS`. Without them it stops before anything is published. Later versions must be signed with the same key, or Android does not install them over the earlier ones.
- iOS: a release always has an unsigned .ipa. With the secrets `IOS_CERTIFICATE_BASE64`, `IOS_CERTIFICATE_PASSWORD` and `IOS_PROVISIONING_PROFILE_BASE64` it also has a signed one, which the devices in that profile can install. It needs a profile for each of `dev.nercone.rcqr`, `dev.nercone.rcqr.capture` and `dev.nercone.rcqr.controls`, in the same secret with an empty line between them. Everybody who downloads that one can read the identifiers of these devices and the name of the certificate's owner in it, so set the secrets only if both may be public.
- The jobs for iOS run on `xcode-27`, as `macos-latest` has Xcode 26.

## Differences

Each application follows the guidelines of its system: Apple's Human Interface Guidelines, and Material 3 Expressive.

| | iOS | Android | Reason |
|---|---|---|---|
| Actions of Create | In the toolbar: save, and a menu with the image and the two formats | Under the preview: a split button for sharing, whose menu has the same entries, and *Save* beside it | Toolbars are for the actions of a screen on iOS; Material has the split button for a choice with a default |
| Color picker | That of the system | A sheet with sliders and a field | Android has none |
| Deleting | Asks for palettes; codes are swiped away or removed in edit mode | Offers to undo in a snackbar | What is usual there |
| Sources for images | A menu in the toolbar | Buttons in a floating toolbar, with the light | Same |
| Problems with an image, and with saving | Alerts | Snackbars for an image, dialogs for saving | iOS has nothing like a snackbar for what must be read |
| Where *Save image* saves | In the photos | In the photos; on Android 8 and 9 in a place that the user chooses | Older versions would need access to all files |
| Where there is little light | The low light mode of the camera, if it has one, and no frame is exposed for more than 1/30 seconds | What the camera does by itself | iOS does the first only for applications that ask for it. Of pictures computed with a hand that shakes, fewer could be read with the 1/24 seconds to which iOS can lengthen exposures |
| Opening the camera from outside | Camera Control, the Action button, Control Center, the Lock Screen | No | Android has nothing that an application can offer for this to all devices |
| A code whose outline is opened | Its picture is the last one of the camera | The next frame that shows it, which takes a moment | The preview of Android goes dark when the camera stops |
| Limit for images | 32 million pixels; larger ones are made smaller. Above 200 million they are refused, and above 64 million if they are neither JPEG, HEIC nor PNG | 32 million, or less if the device has little free memory; larger ones are made smaller | Old devices with Android have little memory. Android makes images smaller while it decodes them. iOS holds some kinds as a whole for that: a GIF of 270 KB with 400 million pixels took 3.4 GB |
| Photos | The picker of the system | The same, or the one for files where the system has none | In its place, AndroidX would open that of Google Play services |
| What was typed but not saved, if the system ends the application | Gone | There again | Android keeps this state itself, and expects it back. iOS would write it to a file of the application, and only what the user saves is to be stored |
| Colors of the application | Its own accent color | Those of the wallpaper, if the system has them | Same |
