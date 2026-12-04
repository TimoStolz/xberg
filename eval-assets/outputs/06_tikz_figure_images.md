# `tikz_figure.pdf`: images returned by `ImageExtractionConfig(extract_images=True)` (xberg 1.5.5)

## Unpatched (arm X2i)
content:
```
# A vector figure

The figure below is drawn with paths only. There is no image XObject in this PDF, so XObject-based image extraction returns nothing, although a reader sees a figure. Text after the figure continues here. y

t sine signal around its mean Figure 1: A sine signal (blue) and its mean (red, dashed).
```
images:
```
null
```

## With `XBERG_LAYOUT_CROPS=1` (arm X5)
content:
```
# A vector figure

The figure below is drawn with paths only. There is no image XObject in this PDF, so XObject-based image extraction returns nothing, although a reader sees a figure. Text after the figure continues here. y

t sine signal around its mean Figure 1: A sine signal (blue) and its mean (red, dashed).

![](image_0.png)
```
images (bbox in PDF points, origin bottom-left):
```
[
 {
  "i": 0,
  "page": 1,
  "w": 792,
  "h": 542,
  "format": "png",
  "kind": "chart",
  "conf": 0.6736393570899963,
  "bbox": [
   212.16,
   535.2,
   402.24,
   665.28
  ],
  "caption": null,
  "source": null,
  "file": "tikz_figure/img000.png"
 }
]
```
