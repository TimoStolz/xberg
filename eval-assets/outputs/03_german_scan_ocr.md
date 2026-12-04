# `german_scan_image_only.pdf`: Tesseract `deu`, hOCR (`markdown`) vs `text` output (xberg 1.5.5)

## tesseract_config.output_format='markdown' (default) (arm X0)
content:
```
splätze fordern.
```
warnings:
```
Tesseract removed 6 OCR line(s) because their dictionary-checkable words were mostly not real words
```

## tesseract_config.output_format='text' (arm X0t)
content:
```
Die Bundesregierung beschließt Maßnahmen zur Verbesserung der Energicef-

fizienz öffentlicher Gebäude.

Die Universitätsbibliotheken erweitern ihre

Öffnungszeiten, während die Studierendenvertretungen zusätzliche Arbeit-

splätze fordern.

Wissenschaftlerinnen untersuchen die Auswirkungen der

Digitalisierung auf Lehrveranstaltungen.
```
warnings:
```
(none)
```

## Source text (`german_scan.tex`)
```
Die Bundesregierung beschließt Maßnahmen zur Verbesserung der Energieeffizienz öffentlicher Gebäude. Die Universitätsbibliotheken erweitern ihre Öffnungszeiten, während die Studierendenvertretungen zusätzliche Arbeitsplätze fordern. Wissenschaftlerinnen untersuchen die Auswirkungen der Digitalisierung auf Lehrveranstaltungen.
```
