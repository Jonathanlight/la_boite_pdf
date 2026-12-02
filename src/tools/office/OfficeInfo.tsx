import { useTranslation } from "react-i18next";

export function OfficeInfo() {
  const { t } = useTranslation();
  return <p className="text-[13px] text-muted">{t("office.info")}</p>;
}
