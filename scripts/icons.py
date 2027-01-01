"""Regenerate macOS and Android artwork from src/pocketpane.svg after npm ci."""
from pathlib import Path
from tempfile import TemporaryDirectory
import shutil
import subprocess
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parents[1]
svg = root / 'src/pocketpane.svg'
res = root / 'android/app/src/main/res'
with TemporaryDirectory() as tmp:
    subprocess.run([root / 'node_modules/.bin/tauri', 'icon', svg, '-o', tmp], cwd=root, check=True)
    for name in ('icon.icns', 'icon.png'):
        shutil.copyfile(Path(tmp) / name, root / 'src-tauri/icons' / name)

# Keep the artwork inside Android's circular adaptive-icon safe zone.
mark = ET.parse(svg).find(".//*[@id='mark']")
for name, size, scale in [('pane', 108, 0.74), ('pane_small', 24, 1.48)]:
    vector = ET.Element('vector', {'xmlns:android': 'http://schemas.android.com/apk/res/android',
        'android:width': f'{size}dp', 'android:height': f'{size}dp',
        'android:viewportWidth': '1024', 'android:viewportHeight': '1024'})
    group = ET.SubElement(vector, 'group', {'android:pivotX': '512', 'android:pivotY': '512',
        'android:scaleX': str(scale), 'android:scaleY': str(scale)})
    for path in mark:
        if size == 24 and path.get('fill') == '#183998':
            continue
        ET.SubElement(group, 'path', {'android:fillColor': '#ffffff' if size == 24 else path.attrib['fill'],
            'android:pathData': path.attrib['d']})
    ET.indent(vector)
    (res / 'drawable').mkdir(exist_ok=True)
    (res / 'drawable' / f'{name}.xml').write_text(ET.tostring(vector, encoding='unicode') + '\n')
