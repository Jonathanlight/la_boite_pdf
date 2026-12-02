; Menu contextuel de l'Explorateur sur les fichiers PDF (utilisateur
; courant) : actions rapides de La Boîte PDF. Retiré à la désinstallation.

!macro LBP_ACTION KEY LABEL ACTION
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.${KEY}" "" "${LABEL}"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.${KEY}" "Icon" "$INSTDIR\${MAINBINARYNAME}.exe"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.${KEY}" "MultiSelectModel" "Player"
  WriteRegStr HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.${KEY}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --action ${ACTION} "%1"'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro LBP_ACTION "sign" "Signer avec La Boîte PDF" "sign"
  !insertmacro LBP_ACTION "merge" "Fusionner avec La Boîte PDF" "merge"
  !insertmacro LBP_ACTION "compress" "Compresser avec La Boîte PDF" "compress"
  !insertmacro LBP_ACTION "convert" "Convertir en Word avec La Boîte PDF" "pdf_to_word"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.sign"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.merge"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.compress"
  DeleteRegKey HKCU "Software\Classes\SystemFileAssociations\.pdf\shell\LaBoitePDF.convert"
!macroend
