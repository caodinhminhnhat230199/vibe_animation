# Vendors the vbie-ffi static library built by scripts/build-ios.sh.
Pod::Spec.new do |s|
  s.name             = 'vbie_flutter'
  s.version          = '0.0.1'
  s.summary          = 'Flutter runtime for vbie animations.'
  s.homepage         = 'http://example.com'
  s.license          = { :type => 'MIT' }
  s.author           = { 'vbie authors' => 'noreply@example.com' }
  s.source           = { :path => '.' }
  # A pod needs a source file to get its own build target, which is where the
  # linker flags below apply.
  s.source_files     = 'vbie_flutter/Sources/vbie_flutter/**/*.{c,h}'
  s.vendored_frameworks = 'vbie_flutter/Frameworks/VbieFFI.xcframework'
  s.dependency 'Flutter'
  s.platform = :ios, '13.0'

  # Nothing in the app references vbie_* at link time (Dart finds them with
  # dlsym via DynamicLibrary.process()), so the linker would skip the archive.
  # -force_load pulls every member into this pod's framework, where the global
  # vbie_* symbols are exported and survive dead stripping.
  slice = '"${PODS_TARGET_SRCROOT}/vbie_flutter/Frameworks/VbieFFI.xcframework/%s/libvbie_ffi.a"'
  s.pod_target_xcconfig = {
    'DEFINES_MODULE' => 'YES',
    # The xcframework's x86_64 simulator slice exists for SPM (which has no EXCLUDED_ARCHS here).
    'EXCLUDED_ARCHS[sdk=iphonesimulator*]' => 'i386 x86_64',
    'OTHER_LDFLAGS[sdk=iphoneos*]' => "$(inherited) -force_load #{slice % 'ios-arm64'}",
    'OTHER_LDFLAGS[sdk=iphonesimulator*]' => "$(inherited) -force_load #{slice % 'ios-arm64_x86_64-simulator'}",
  }
end
