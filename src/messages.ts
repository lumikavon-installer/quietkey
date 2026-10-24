/** Native messages keep their original wire value; translate only for presentation. */
const messages: Record<string, string> = {
  "Invalid or unsupported QuietKey export file.":
    "QuietKey 文件无效、密码不正确或版本不受支持。",
  "The entry has no title.": "条目缺少标题。",
  "An unnamed empty group was not imported.": "未导入没有名称的空分组。",
  "The entry has an invalid expiry timestamp.": "条目的到期时间无效。",
  "The entry expires but has no valid expiry timestamp.":
    "条目设置了到期，但缺少有效到期时间。",
  "Choose the title column and confirm the field mapping before importing.":
    "导入前请选择标题列并确认字段映射。",
  "The row has a different number of columns from the header.":
    "此行的列数与表头不一致。",
  "Attachments, history, custom fields, TOTP, auto-type settings and other source metadata are not migrated. Keep the original vault.":
    "附件、历史、自定义字段、动态验证码、自动输入设置及其他来源元数据不会迁移，请保留原密码库。",
  "Unmapped CSV columns, including custom fields, TOTP or source timestamps, are not migrated. Keep the original export.":
    "未映射的 CSV 列（包括自定义字段、动态验证码及来源时间戳）不会迁移，请保留原导出文件。",
  "The selected file is empty.": "所选文件为空。",
  "The import exceeds supported size or record limits.":
    "导入数据超出支持的大小或记录数量限制。",
  "The CSV is malformed or is not UTF-8.": "CSV 格式错误或未使用 UTF-8 编码。",
  "Invalid mapping. Password columns cannot map to visible fields.":
    "字段映射无效，密码列不能映射到可见字段。",
  "The XML is malformed or uses an unsupported encoding.":
    "XML 格式错误或使用了不支持的编码。",
  "Only KeePass XML 1.0 is supported. DTDs, external entities and namespaces are refused.":
    "仅支持 KeePass XML 1.0，不接受 DTD、外部实体和命名空间。",
  "This XML contains protected ciphertext. Import the original KDBX or a plaintext KeePass XML export.":
    "此 XML 含受保护的密文，请导入原始 KDBX 或 KeePass 明文 XML 导出文件。",
  "The KDBX is malformed, truncated or failed integrity verification.":
    "KDBX 格式错误、内容不完整或完整性校验失败。",
  "Only supported KDBX 3.1, 4.0 and 4.1 files are accepted.":
    "仅接受受支持的 KDBX 3.1、4.0 和 4.1 文件。",
  "This KDBX uses unsupported key derivation parameters.":
    "此 KDBX 使用了不支持的密钥派生参数。",
  "The KDBX key derivation settings exceed safe import limits. Reduce settings in a source-vault copy using KeePass.":
    "KDBX 密钥派生设置超出安全导入限制，请使用 KeePass 在来源密码库副本中降低设置。",
  "The password/key is incorrect or KDBX authentication failed. Key-file and hardware/challenge-response authentication are unsupported.":
    "密码或密钥错误，或 KDBX 认证失败。不支持密钥文件及硬件挑战应答认证。",
  "Enter the KDBX master password. Key-file and hardware/challenge-response authentication are unsupported.":
    "请输入 KDBX 主密码。不支持密钥文件及硬件挑战应答认证。",
  "The password is incorrect or the vault is damaged.":
    "密码错误或密码库已损坏。",
  "The operation could not be completed. Please try again.":
    "操作未能完成，请重试。",
  "Master password changed. Use your new password. Existing external backups still need their original password.":
    "主密码已修改，请使用新密码。已有外部备份仍需原密码。",
  "Master password changed. Use your new password for this vault. An older recovery copy may still need the old password.":
    "主密码已修改，请使用新密码解锁当前库。旧恢复副本可能仍需旧密码。",
  "The operation was interrupted or its selection expired. Reopen the view and try again.":
    "操作已中断或文件选择已过期，请重新打开页面后重试。",
  "An operation completed while the session changed. Do not repeat it blindly. Unlock and check the saved vault first.":
    "操作已完成，但会话随后改变。请先解锁并核对保存结果，勿盲目重试。",
};
export function localizeMessage(message: string): string {
  if (document.documentElement.lang !== "zh-CN") return message;
  if (messages[message]) return messages[message];
  // Several native errors carry Chinese and English for non-UI clients.
  const chinese = message.split(" / ")[0];
  return /[\u3400-\u9fff]/.test(chinese) ? chinese : message;
}
