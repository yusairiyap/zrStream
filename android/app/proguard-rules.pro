# Rust calls these by name.
-keep interface com.zr.zrstream.Core$Host { *; }
-keepclassmembers class * implements com.zr.zrstream.Core$Host { *; }
-keepclasseswithmembernames class * { native <methods>; }
