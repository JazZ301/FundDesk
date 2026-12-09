#!/bin/sh
set -eu

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SOURCE="$ROOT/src-tauri/mobile/android-widget"
TARGET="$ROOT/src-tauri/gen/android/app/src/main"

if [ ! -d "$TARGET" ]; then
  echo "Android project not initialized; skipping widget files."
  exit 0
fi

mkdir -p "$TARGET/java/app/funddesk/mobile"
cp "$SOURCE/FundDeskWidgetProvider.kt" "$TARGET/java/app/funddesk/mobile/FundDeskWidgetProvider.kt"
mkdir -p "$TARGET/res/layout" "$TARGET/res/drawable" "$TARGET/res/xml"
cp "$SOURCE/res/layout/funddesk_widget.xml" "$TARGET/res/layout/funddesk_widget.xml"
cp "$SOURCE/res/drawable/funddesk_widget_background.xml" "$TARGET/res/drawable/funddesk_widget_background.xml"
cp "$SOURCE/res/xml/funddesk_widget_info.xml" "$TARGET/res/xml/funddesk_widget_info.xml"

ICON_SOURCE="$ROOT/src-tauri/icons/android"
if [ -d "$ICON_SOURCE" ]; then
  cp -R "$ICON_SOURCE"/. "$TARGET/res/"
fi

STRINGS="$TARGET/res/values/strings.xml"
if ! grep -q "funddesk_widget_description" "$STRINGS"; then
  python3 - "$STRINGS" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
text = path.read_text()
text = text.replace(
    "</resources>",
    '    <string name="funddesk_widget_description">上证、涨跌幅和当日收益</string>\n</resources>'
)
path.write_text(text)
PY
fi

MANIFEST="$TARGET/AndroidManifest.xml"
if ! grep -q "FundDeskWidgetProvider" "$MANIFEST"; then
  python3 - "$MANIFEST" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
text = path.read_text()
receiver = '''
        <receiver
            android:name=".FundDeskWidgetProvider"
            android:exported="false">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
                <action android:name="app.funddesk.mobile.WIDGET_REFRESH" />
            </intent-filter>
            <meta-data
                android:name="android.appwidget.provider"
                android:resource="@xml/funddesk_widget_info" />
        </receiver>
'''
text = text.replace("    </application>", receiver + "    </application>")
path.write_text(text)
PY
fi

echo "FundDesk Android widget applied."
