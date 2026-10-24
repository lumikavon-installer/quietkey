import { Field } from "./ui";
import { useLanguage } from "./desktop";

export const validPin = (pin: string) => /^[0-9]{6,12}$/.test(pin);

export function PinInput({
  value,
  onChange,
  disabled = false,
  confirm = false,
  autoFocus = false,
}: {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  confirm?: boolean;
  autoFocus?: boolean;
}) {
  const t = useLanguage();
  return (
    <Field
      label={confirm ? t("Confirm PIN", "确认 PIN") : "PIN"}
      hint={confirm ? undefined : t("Use 6–12 digits.", "请输入 6–12 位数字。")}
    >
      <input
        type="password"
        inputMode="numeric"
        pattern="[0-9]{6,12}"
        minLength={6}
        maxLength={12}
        autoComplete="off"
        autoFocus={autoFocus}
        required
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value)}
      />
    </Field>
  );
}
