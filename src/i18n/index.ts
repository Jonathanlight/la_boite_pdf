import i18n from "i18next";
import { initReactI18next } from "react-i18next";

import en from "./en.json";
import fr from "./fr.json";

void i18n.use(initReactI18next).init({
  resources: { fr: { translation: fr }, en: { translation: en } },
  lng: navigator.language.toLowerCase().startsWith("fr") ? "fr" : "en",
  fallbackLng: "fr",
  interpolation: { escapeValue: false },
});

export default i18n;
