# Add project specific ProGuard rules here.
-keep class com.courseplanner.desktop.AndroidSecretStore { public static *; }
-keep class com.courseplanner.desktop.AndroidDynamicColor { public static *; }
-keep class com.courseplanner.desktop.AndroidSystemBridge { public static *; }
-keep class com.courseplanner.desktop.ReminderScheduler { public static *; }
-keep class com.courseplanner.desktop.WidgetNavigation { public static *; }
-keep class com.courseplanner.desktop.LanNetwork { public static *; }
-keep class com.courseplanner.desktop.MainActivity { *; }
-keep class com.courseplanner.desktop.QrScanActivity { *; }
-keep class com.journeyapps.barcodescanner.** { *; }
-keep class com.google.zxing.** { *; }
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile
