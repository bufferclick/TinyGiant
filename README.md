# TinyGiant

A Rust NativeActivity Android app that displays its measured EGL swap rate and
compares live motion with 60 FPS and 30 FPS sampled-motion demos. Each row has
three squares moving right and wrapping smoothly through the track edges. The counter is
successful swaps per elapsed second, averaged over roughly one second. It is not
a measurement of physical display scanout: Android's compositor, the display
refresh rate, the driver and backpressure may limit or drop frames even when the
app requests an uncapped swap interval. The demos cannot display more distinct
frames than the device actually presents. No device overclocking is attempted.

## Download

Download the `.apk` attachment from GitHub Releases. The APK is signed with a
CI debug key for easy testing; it is not suitable for production distribution
and builds from different keys may require uninstalling an older version first.

## Build

Install Android SDK 34, the NDK, Java 17, Gradle 8.9, Rust Android targets and
`cargo-ndk`, then run:

```sh
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o app/src/main/jniLibs build --release
gradle assembleRelease
```

The APK is `app/build/outputs/apk/release/app-release.apk`. The application
logic is Rust; Android requires a manifest and Gradle packaging configuration.
The workflow also uploads an Actions artifact (GitHub wraps artifacts in ZIPs).
Publishing a GitHub release triggers a build that attaches the APK itself.
