# UniFFI/JNA
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class com.pioneerhash.ehash.core.** { *; }

# Kotlin serialization
-keepattributes *Annotation*
-keep class kotlinx.serialization.** { *; }
