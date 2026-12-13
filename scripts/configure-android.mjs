import { cpSync, readFileSync, writeFileSync } from 'node:fs';

const root = 'src-tauri/gen/android';
const main = root + '/app/src/main';
const pkg = main + '/java/com/jonahclarsen/hug';
const read = file => readFileSync(file, 'utf8');
const write = (file, transform) => writeFileSync(file, transform(read(file)));
const repository = process.env.HUG_ANDROID_REPOSITORY || '';
if (repository && !/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error('Invalid GitHub release repository.');

for (const file of ['HugBridge.kt', 'HugUpdater.kt']) cpSync('android/' + file, pkg + '/' + file);
cpSync('android/ic_food_reminder.xml', main + '/res/drawable/ic_food_reminder.xml');
cpSync('src-tauri/icons/android', main + '/res', { recursive: true });

write(pkg + '/MainActivity.kt', text => text.includes('HugBridge.attach') ? text : text.replace(
  'super.onCreate(savedInstanceState)', `super.onCreate(savedInstanceState)
    HugBridge.attach(this)
    androidx.core.view.ViewCompat.setOnApplyWindowInsetsListener(findViewById(android.R.id.content)) { view, insets ->
      val bars = insets.getInsets(androidx.core.view.WindowInsetsCompat.Type.systemBars() or androidx.core.view.WindowInsetsCompat.Type.displayCutout() or androidx.core.view.WindowInsetsCompat.Type.ime())
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      insets
    }`));

write(main + '/AndroidManifest.xml', text => {
  const meta = `<meta-data android:name="hug.update_repo" android:value="${repository}" />`;
  if (text.includes('hug.update_repo')) return text.replace(/<meta-data android:name="hug.update_repo"[^]*?\/>/, meta);
  return text.replace('<application', `<uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
    <uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />
    <uses-permission android:name="android.permission.UPDATE_PACKAGES_WITHOUT_USER_ACTION" />
    <application android:allowBackup="false"`).replace('</application>', `
        ${meta}
        <receiver android:name=".HugUpdateReceiver" android:exported="false" />
        <receiver android:name=".ReminderReceiver" android:exported="false">
          <intent-filter>
            <action android:name="android.intent.action.BOOT_COMPLETED" />
            <action android:name="android.intent.action.TIME_SET" />
            <action android:name="android.intent.action.TIMEZONE_CHANGED" />
            <action android:name="android.app.action.SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED" />
          </intent-filter>
        </receiver>
    </application>`);
});
const gradle = root + '/app/build.gradle.kts';
write(gradle, text => {
  if (text.includes('HUG_ANDROID_KEYSTORE')) return text;
  return text.replace('    buildTypes {', `    if (System.getenv("HUG_ANDROID_KEYSTORE") != null) {
        signingConfigs.create("hugRelease") {
            storeFile = file(System.getenv("HUG_ANDROID_KEYSTORE"))
            storePassword = System.getenv("HUG_ANDROID_KEYSTORE_PASSWORD")
            keyAlias = "hug"
            keyPassword = System.getenv("HUG_ANDROID_KEYSTORE_PASSWORD")
        }
    }
    buildTypes {`).replace('getByName("release") {', 'getByName("release") {\n            signingConfig = signingConfigs.findByName("hugRelease")');
});
write(root + '/app/proguard-rules.pro', text => text.includes('HugBridge') ? text :
  text + '\n-keep class com.jonahclarsen.hug.HugBridge { *; }\n');
