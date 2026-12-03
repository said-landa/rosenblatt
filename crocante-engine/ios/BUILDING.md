# iPhone build

`Rosenblatt.xcodeproj` links the native Rust engine as a static library. Its Objective-C entry point supplies the app's Application Support directory to `rosenblatt_main`, then winit starts UIKit and owns the application lifecycle. The target is landscape iPhone with an iOS 16 deployment minimum.

Install Xcode with the iOS SDK and Rust with the targets for a physical iPhone and an Apple Silicon simulator.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

Run these commands from `crocante-engine/ios`.

```sh
./build.sh simulator ARCHS=arm64
./build.sh device
```

These commands create unsigned app bundles under `build/DerivedData/Build/Products/Debug-iphonesimulator` and `Release-iphoneos`. The simulator bundle can run in an installed iPhone simulator. A physical iPhone requires signing and provisioning.

Open `Rosenblatt.xcodeproj` to choose a simulator or connected iPhone and run the app. Xcode's Compile Rust build phase selects the Rust target matching the selected SDK and architecture. Cargo checks `Cargo.lock` and incrementally rebuilds the engine each time. For an Intel Mac simulator, install `x86_64-apple-ios` and use `ARCHS=x86_64`.

## Signing and archives

Copy `Signing.xcconfig.example` to `Signing.xcconfig` and enter the existing bundle identifier, Apple development team, app version, and an unused build number. `Signing.xcconfig` is ignored by Git. Reusing the retained App Store Connect identity requires supplying those same values.

```sh
cp -n Signing.xcconfig.example Signing.xcconfig
./build.sh archive
```

The result is `build/Rosenblatt.xcarchive`. The same settings can be passed as Xcode build settings on the command line. Automatic signing uses locally available provisioning assets. If Xcode needs to create or update provisioning, complete that through Xcode's Signing & Capabilities settings. The build scripts do not request provisioning updates or upload to Apple.

An unsigned archive can be generated for local packaging verification with `./build.sh archive CODE_SIGNING_ALLOWED=NO`.

## Install through TestFlight

The app owner performs these signing and upload steps using the existing Apple Developer account and App Store Connect app.

1. Confirm `Signing.xcconfig` has the existing app's exact bundle identifier and development team. Set the version appropriately and choose a new build number greater than the most recent uploaded build for that version. Open `Rosenblatt.xcodeproj` and select the Rosenblatt scheme.
2. In Xcode's Signing & Capabilities settings, select the matching team and resolve any signing or provisioning issues. Select Any iOS Device as the run destination, then choose Product > Archive. If you archive with `./build.sh archive`, open `build/Rosenblatt.xcarchive` in Xcode Organizer.
3. In Xcode Organizer, select the new archive and choose Distribute App. Select the App Store Connect upload destination and follow the validation and upload prompts. Some Xcode versions label the preset TestFlight & App Store. Uploading associates the build with the existing app through its bundle identifier. [Apple's distribution guide](https://developer.apple.com/documentation/xcode/distributing-your-app-for-beta-testing-and-releases)
4. Open the existing app in App Store Connect > TestFlight. Wait for Apple to finish processing the uploaded build. Resolve any displayed compliance, export-encryption, or test-information questions using the app's actual behavior. Confirm the build becomes available for testing. [Apple's build status guide](https://developer.apple.com/help/app-store-connect/test-a-beta-version/view-build-status-and-metrics/)
5. Under Internal Testing, open the existing tester group and choose Add Builds, then select the new build. If automatic distribution is already enabled for that group, confirm the new build appears there. The intended tester must already belong to the group or be invited by the app owner. [Apple's internal testing guide](https://developer.apple.com/help/app-store-connect/test-a-beta-version/add-internal-testers/)
6. On the iPhone, open TestFlight using the Apple Account associated with the tester invitation. Accept the invitation if needed, select Rosenblatt, and tap Install or Update. Open the app in landscape and test gathering, building, background/resume, and progress after relaunch.

If the selected group uses external testers, Apple's TestFlight App Review applies. The first build submitted for external testing requires a full beta review, and later builds for the same version may also require review. Supply the requested test information and wait for approval before expecting external installation. [Apple's external testing guide](https://developer.apple.com/help/app-store-connect/test-a-beta-version/invite-external-testers/)

The app includes a launch background, a privacy manifest for local file metadata and elapsed-time measurements, and the retained legacy Lab icon as a provisional icon. Update these declarations and art when the app's behavior or branding changes.

The integration follows [winit's iOS static-library guidance](https://docs.rs/winit/latest/winit/platform/ios/index.html) and [Rust's Apple iOS target documentation](https://doc.rust-lang.org/rustc/platform-support/apple-ios.html). The launch configuration follows [Apple's launch-screen documentation](https://developer.apple.com/documentation/xcode/specifying-your-apps-launch-screen/).
