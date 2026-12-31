"""Build the fallback font from @fontsource-variable/noto-sans-sc 6.0.1.
Optional maintainer tool. Requires fonttools[woff]. No Python needed at runtime."""
import shutil
import sys

from .. import PROJECT as root


def characters(windows):
    chars = "".join(s.read_text() for s in (root / "src").rglob("*.rs"))
    chars += "任务名称进度新建项目处理对话代码开发工作计划研究构建进展分析验证本地资料读取表格制作产品视觉功能调整修复测试字幕内容报告说明文件脚本编写方案链接下载绘制人工智能编辑设置商品标题生成图片设计模型优化视频整理平台方案会议项目更新图标演示测试单并行数据查看提醒慢运行中·…"
    chars += "ÄÖÜäöüß"
    # Kana for the Japanese picker and for titles on machines without a Japanese font.
    chars += "".join(chr(n) for n in (*range(0x3041, 0x3097), *range(0x30a1, 0x30fb)))
    if windows:
        # GB 2312 level 1, for readable titles even on systems with no CJK fonts.
        chars += "".join(bytes([a, b]).decode("gb2312", errors="ignore")
                       for a in range(0xb0, 0xd8) for b in range(0xa1, 0xff))
        chars += "「」【】（）·×—，。：、！‐–…‒“”‘’《》？"
        # Also include the common first-level kanji from JIS X 0208.
        chars += "".join(bytes([a, b]).decode("euc_jp", errors="ignore")
                       for a in range(0xb0, 0xd0) for b in range(0xa1, 0xff))
    want = set(map(ord, (c for c in chars if ord(c) > 126))) | set(range(32, 127))
    return want


def build(windows):
    # Optional fonttools is needed only when the maintainer builds fonts.
    from fontTools.ttLib import TTFont
    from fontTools.fontBuilder import FontBuilder
    from fontTools.pens.ttGlyphPen import TTGlyphPen
    from fontTools.pens.recordingPen import DecomposingRecordingPen

    base = root / "work/tools/fonts/package"
    assets = root / "assets"
    want = characters(windows)
    glyphs = {".notdef":TTGlyphPen(None).glyph()}
    advances = {".notdef":(1000, 0)}
    cmap = {}
    for f in sorted((base / "files").glob("*.woff2")):
        font = TTFont(f)
        ids = font.getBestCmap()
        keep = set(ids) & want
        if not keep:
            continue
        gs = font.getGlyphSet(location={"wght":520})
        for u in sorted(keep):
            key = f"u{u:04X}"
            g = gs[ids[u]]
            rec = DecomposingRecordingPen(gs)
            g.draw(rec)
            out = TTGlyphPen(None)
            rec.replay(out)
            glyphs[key] = out.glyph()
            advances[key] = (round(g.width), round(g.lsb))
            cmap[u] = key
        want -= keep
        if not want:
            break
    b = FontBuilder(1000, isTTF=True)
    b.setupGlyphOrder(list(glyphs))
    b.setupCharacterMap(cmap)
    b.setupGlyf(glyphs)
    b.setupHorizontalMetrics(advances)
    b.setupHorizontalHeader(ascent=880, descent=-120)
    b.setupNameTable(dict(
        familyName="Glance UI Fallback", styleName="Regular", uniqueFontIdentifier="Glance UI Fallback v1",
        fullName="Glance UI Fallback", psName="GlanceUIFallback",
        copyright="Copyright 2014-2021 Adobe. Derived from Noto Sans SC.",
        licenseDescription="SIL Open Font License, Version 1.1", licenseInfoURL="https://openfontlicense.org/",
    ))
    b.setupOS2(sTypoAscender=880, sTypoDescender=-120, usWinAscent=960, usWinDescent=180)
    b.setupPost()
    b.save(assets / ("GlanceWin.ttf" if windows else "GlanceUI.ttf"))
    shutil.copyfile(base / "LICENSE", assets / "OFL.txt")
    return len(cmap), want


def main():
    count, missing = build("--windows" in sys.argv)
    print(f"Glyphs: {count}. Missing: {''.join(map(chr, sorted(missing)))[:90]}")
