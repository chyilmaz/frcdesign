"""Writes icon.svg, the icon of the application, and wolf.svg into the current directory"""
# Faceted wolf head; right half is given, the left one is its mirror. 1024 grid, centre x = 512
R=[ # (shade, points)
 ("#ff5a5f",[(512,330),(600,300),(640,400),(512,470)]),            # forehead
 ("#c8102e",[(600,300),(770,150),(742,330),(640,400)]),            # ear, inner side
 ("#8f0a22",[(770,150),(800,390),(742,330)]),                      # ear, outer side
 ("#e5203c",[(640,400),(742,330),(800,390),(830,560),(700,520)]),  # cheek top
 ("#a50d27",[(830,560),(700,520),(640,640),(740,720)]),            # cheek low
 ("#ffffff",[(560,505),(690,455),(660,520),(585,545)]),            # eye
 ("#f2394f",[(512,470),(640,400),(700,520),(690,455),(560,505),(585,545),(590,690),(512,690)]),# nose bridge
 ("#7d0a1f",[(585,545),(660,520),(690,455),(700,520),(640,640),(590,690)]), # under eye
 ("#c8102e",[(590,690),(640,640),(740,720),(600,830)]),            # jaw
 ("#1b0207",[(512,690),(590,690),(560,765),(512,790)]),            # nose
 ("#e9e2e4",[(512,790),(560,765),(590,690),(600,830),(512,900)]),  # chin
]
def poly(c,p): return f'<polygon fill="{c}" stroke="{c}" stroke-width="2" stroke-linejoin="round" points="'+' '.join(f'{x},{y}' for x,y in p)+'"/>'
def dark(c):
    r=[int(c[i:i+2],16) for i in (1,3,5)]; return '#%02x%02x%02x'%tuple(int(v*0.84) for v in r)
W=''.join(poly(c,p)+poly(c if c in('#ffffff','#1b0207') else dark(c),[(1024-x,y) for x,y in p]) for c,p in R)
open('wolf.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="190 130 644 790">{W}</svg>')
icon=f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#4a0a18"/><stop offset="1" stop-color="#170307"/></linearGradient><linearGradient id="e" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".35"/><stop offset=".5" stop-color="#fff" stop-opacity=".05"/></linearGradient></defs>
<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#g)"/><rect x="104" y="104" width="816" height="816" rx="182" fill="none" stroke="url(#e)" stroke-width="8"/>
<g transform="translate(512 512) scale(.80) translate(-512 -527)">{W}</g></svg>'''
open('icon.svg','w').write(icon)
open('icon.html','w').write(f'<body style="margin:0">{icon.replace("<svg ","<svg width=1024 height=1024 style=display:block ")}')
open('sheet.html','w').write('<body style="margin:20px;background:#ddd">'+''.join(f'<img src=icon.svg width={s}> ' for s in (400,128,64,32,18)))
