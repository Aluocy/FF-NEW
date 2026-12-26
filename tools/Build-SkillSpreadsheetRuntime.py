"""Rebuild the private spreadsheet runtime from locally installed pinned distributions."""
from importlib.metadata import distribution
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED, ZipInfo

root = Path(__file__).resolve().parents[1] / 'src-tauri' / 'skills'
with ZipFile(root / 'spreadsheet_runtime.zip', 'w', ZIP_DEFLATED) as out:
    for name, version in [('openpyxl','3.1.5'),('et_xmlfile','2.0.0')]:
        dist = distribution(name)
        if dist.version != version:
            raise ValueError(f'Expected {name} {version}, got {dist.version}')
        for f in sorted(dist.files or []):
            rel = f.as_posix()
            if (rel.startswith(name+'/') and rel.endswith('.py')) or any(s in rel for s in ('LICENCE','AUTHORS')):
                info = ZipInfo(rel)
                info.compress_type = ZIP_DEFLATED
                out.writestr(info, dist.locate_file(f).read_bytes())
