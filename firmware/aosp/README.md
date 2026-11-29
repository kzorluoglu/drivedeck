# DriveDeck Android

This Android 13 product uses standard AOSP. The dashboard is compiled into `com.android.systemui`. The dock opens an app picker over the dashboard. A WindowManager Shell TaskView hosts compatible apps in that window while the vehicle view and dock stay in place. The dashboard displays a message when it cannot host an app. The product replaces the stock launcher with the dashboard entry in SystemUI.

The vehicle illustration comes from the repository's `app/src/main/assets/car/concept-011.glb` model.

## Build from source

Use a Linux x86_64 AOSP build host with an `android-13.0.0_r83` checkout. From this repository run `bash firmware/aosp/prepare-aosp.sh /path/to/aosp`. The script installs the product definition and the source changes for the stock SystemUI module. From the AOSP checkout root run:

```bash
source build/envsetup.sh
lunch drivedeck_android-userdebug
m emu_img_zip
```

[AOSP build host requirements](https://source.android.com/docs/setup/start/requirements) · [Custom emulator images](https://source.android.com/docs/setup/test/avd)

Use a 1920 × 720 landscape AVD at 238 dpi. Check that Android launches the SystemUI dashboard, that the dock remains visible while a resizable app opens over the dashboard, and that apps which cannot be hosted leave the dashboard on screen. Physical TBox support requires a separate device build and a verified recovery path.
