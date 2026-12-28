"""Generate synthetic Code 39 *1* stock checks in PDF points."""
from pathlib import Path

for name, width, height in [('label', 100, 150), ('pair', 100, 150), ('carrier-pair', 290 * 25.4 / 72, 431 * 25.4 / 72), ('a6-batch', 105, 148), ('a4', 210, 297), ('4x6', 101.6, 152.4)]:
    w, h = width * 72 / 25.4, height * 72 / 25.4
    x = 36
    marks = []
    for pattern in ['nwnnwnwnn', 'wnnwnnnnw', 'nwnnwnwnn']:
        for index, bar in enumerate(pattern):
            size = 10 if bar == 'w' else 5
            if index % 2 == 0:
                marks.append(f'{x} 160 {size} 65 re f')
            x += size
        x += 5
    stream = f'''1 w 18 18 {w-36:.2f} {h-36:.2f} re S
BT /F 18 Tf 36 340 Td (PrintFerry / Test) Tj
0 -35 Td /F 13 Tf ({width:.4g} x {height:.4g} mm) Tj
0 -171 Td (Code 39 / 1) Tj ET
0 0 0 rg
''' + '\n'.join(marks) + '\n'
    objects = ['<< /Type /Catalog /Pages 2 0 R >>',
               '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
               f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.3f} {h:.3f}] /Resources << /Font << /F 4 0 R >> >> /Contents 5 0 R >>',
               '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
               f'<< /Length {len(stream)} >>\nstream\n{stream}endstream']
    pages = {'pair': 2, 'carrier-pair': 2, 'a6-batch': 5}.get(name, 1)
    kids = ['3 0 R']
    for page in range(2, pages + 1):
        content = stream.replace('PrintFerry / Test', f'PrintFerry / {page:04}')
        kids.append(f'{len(objects) + 1} 0 R')
        objects.append(objects[2].replace('5 0 R', f'{len(objects) + 2} 0 R'))
        objects.append(objects[4].replace(stream, content))
    objects[1] = f"<< /Type /Pages /Kids [{' '.join(kids)}] /Count {pages} >>"
    count = len(objects) + 1
    pdf = '%PDF-1.4\n'
    offsets = ''
    for i, obj in enumerate(objects, 1):
        offsets += f'{len(pdf):010d} 00000 n \n'
        pdf += f'{i} 0 obj\n{obj}\nendobj\n'
    pdf += f'xref\n0 {count}\n0000000000 65535 f \n{offsets}trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{len(pdf)}\n%%EOF\n'
    Path(__file__).with_name(name+'.pdf').write_bytes(pdf.encode('ascii'))
