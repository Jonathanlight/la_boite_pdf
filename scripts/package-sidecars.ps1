# Prépare les composants embarqués dans l'installeur Windows (x64) :
#   src-tauri\resources\pdfium\       pdfium.dll
#   src-tauri\resources\sidecars\qpdf\      binaires officiels qpdf (MSVC)
#   src-tauri\resources\sidecars\tesseract\ Tesseract (UB Mannheim) + tessdata
#   src-tauri\resources\sidecars\libreoffice\  LibreOffice (image administrative du MSI)
#   src-tauri\resources\licenses\
# Chaque téléchargement est vérifié par son empreinte SHA-256. Rien n'est
# installé sur le système : le MSI et l'installeur Tesseract sont extraits
# dans un dossier temporaire. Utilisé par la CI de publication.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$Root = Split-Path -Parent $PSScriptRoot
$Out = Join-Path $Root "src-tauri\resources"
$Tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory -Force $Tmp | Out-Null

function Fetch($Url, $File, $Sha) {
  Write-Host "-> $Url"
  Invoke-WebRequest -Uri $Url -OutFile $File -MaximumRetryCount 3
  $got = (Get-FileHash -Algorithm SHA256 $File).Hash.ToLower()
  if ($got -ne $Sha) { throw "Empreinte inattendue pour ${Url} : $got" }
}

$Qpdf = "12.4.2"
$Lo = "26.2.7"
$Tessdata = "87416418657359cb625c412a48b6e1d6d41c29bd"

if (Test-Path $Out) { Remove-Item -Recurse -Force $Out }
New-Item -ItemType Directory -Force "$Out\pdfium", "$Out\sidecars", "$Out\licenses" | Out-Null

# PDFium (script dédié, empreintes épinglées).
bash "$Root/scripts/fetch-pdfium.sh" win-x64
Copy-Item "$Root\vendor\pdfium\win-x64\bin\pdfium.dll" "$Out\pdfium\"
Copy-Item "$Root\vendor\pdfium\win-x64\LICENSE" "$Out\licenses\PDFium.txt"

# qpdf : binaires officiels MSVC.
Fetch "https://github.com/qpdf/qpdf/releases/download/v$Qpdf/qpdf-$Qpdf-msvc64.zip" "$Tmp\qpdf.zip" "db87077e683630c1217e0e8f9a20a9749d952ab676e881c3689187763a5de25d"
Expand-Archive "$Tmp\qpdf.zip" "$Tmp\qpdf"
$qexe = Get-ChildItem -Recurse "$Tmp\qpdf" -Filter qpdf.exe | Select-Object -First 1
Copy-Item -Recurse (Split-Path -Parent $qexe.Directory.FullName) "$Out\sidecars\qpdf"
& "$Out\sidecars\qpdf\bin\qpdf.exe" --version | Select-Object -First 1

# Tesseract : installeur UB Mannheim (Apache-2.0), extrait avec 7-Zip
# (aucune installation).
Fetch "https://github.com/UB-Mannheim/tesseract/releases/download/v5.4.0.20240606/tesseract-ocr-w64-setup-5.4.0.20240606.exe" "$Tmp\tess.exe" "c885fff6998e0608ba4bb8ab51436e1c6775c2bafc2559a19b423e18678b60c9"
& 7z x "$Tmp\tess.exe" "-o$Tmp\tesseract" -y | Out-Null
if ($LASTEXITCODE -ne 0) { throw "extraction de Tesseract impossible" }
Remove-Item -Recurse -Force "$Tmp\tesseract\`$PLUGINSDIR" -ErrorAction SilentlyContinue
Copy-Item -Recurse "$Tmp\tesseract" "$Out\sidecars\tesseract"
Remove-Item -Recurse -Force "$Out\sidecars\tesseract\tessdata\*" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$Out\sidecars\tesseract\tessdata" | Out-Null
Fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$Tessdata/eng.traineddata" "$Out\sidecars\tesseract\tessdata\eng.traineddata" "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2"
Fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$Tessdata/fra.traineddata" "$Out\sidecars\tesseract\tessdata\fra.traineddata" "ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca"
Fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$Tessdata/osd.traineddata" "$Out\sidecars\tesseract\tessdata\osd.traineddata" "9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff"
Remove-Item -Force "$Out\sidecars\tesseract\uninstall.exe" -ErrorAction SilentlyContinue
& "$Out\sidecars\tesseract\tesseract.exe" --version | Select-Object -First 1

# LibreOffice : image administrative du MSI officiel (aucune installation).
Fetch "https://download.documentfoundation.org/libreoffice/stable/$Lo/win/x86_64/LibreOffice_${Lo}_Win_x86-64.msi" "$Tmp\lo.msi" "480fecf759fc6393bd614fbf43753eb95a8198fc1a065d41b727e3b664cd1e59"
Start-Process -Wait -FilePath msiexec.exe -ArgumentList "/a", "`"$Tmp\lo.msi`"", "/qn", "TARGETDIR=`"$Tmp\lo`""
$soffice = Get-ChildItem -Recurse "$Tmp\lo" -Filter soffice.exe | Select-Object -First 1
Copy-Item -Recurse (Split-Path -Parent $soffice.Directory.FullName) "$Out\sidecars\libreoffice"
Remove-Item -Force (Get-ChildItem "$Out\sidecars\libreoffice" -Filter *.msi -ErrorAction SilentlyContinue).FullName -ErrorAction SilentlyContinue
& "$Out\sidecars\libreoffice\program\soffice.com" --version | Select-Object -First 1

Copy-Item "$Root\crates\pdf-core\assets\fonts\LICENSE-Liberation.txt" "$Out\licenses\Liberation-fonts.txt"
Get-ChildItem $Out | ForEach-Object { "{0,-12} {1:N0} Mo" -f $_.Name, ((Get-ChildItem -Recurse $_.FullName | Measure-Object Length -Sum).Sum / 1MB) }
Remove-Item -Recurse -Force $Tmp
Write-Host "Composants prêts dans $Out"
