# Rust calls these by name.
-keep interface com.zr.zrstream.Core$Host { *; }
-keepclassmembers class * implements com.zr.zrstream.Core$Host { *; }
-keepclasseswithmembernames class * { native <methods>; }
# The code scanner makes these from their names. Its own rule keeps the class, but no longer the
# way to make one, and then the app ends as soon as someone wants to scan.
-keep class * implements com.google.firebase.components.ComponentRegistrar { <init>(); }
