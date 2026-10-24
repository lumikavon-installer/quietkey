"""Static recovered-configuration checks only; never launch browser/native code."""
import json
from pathlib import Path
import re
import shlex
import unittest

ROOT=Path(__file__).resolve().parents[2]
def source(name): return (ROOT/name).read_text(encoding='utf-8')
def unsafe(value):
    return any(flag in value for flag in ('--no-sandbox','--disable-setuid-sandbox','--disable-web-security','--ignore-certificate-errors')) or re.search(r'(?:ignoreHTTPSErrors|bypassCSP)\s*:\s*true|chromiumSandbox\s*:\s*false',value) is not None


class ConfigDefaultTests(unittest.TestCase):
    def test_browser_sandbox_and_explicit_executable(self):
        text=source('playwright.config.ts')
        self.assertFalse(unsafe(text))
        self.assertRegex(text,r'chromiumSandbox\s*:\s*true')
        self.assertIn('process.env.CHROMIUM_PATH',text)
        self.assertNotIn('/usr/bin/chromium',text)
        self.assertNotRegex(text,r'\bargs\s*:')
        self.assertIn('http://127.0.0.1:1420',text)

    def test_security_guard_rejects_known_unsafe_controls(self):
        for value in ('args: ["--no-sandbox"]','args: ["--ignore-certificate-errors"]','bypassCSP: true','ignoreHTTPSErrors: true','chromiumSandbox: false'):
            self.assertTrue(unsafe(value))

    def test_frontend_servers_are_local_and_no_implicit_install_hooks(self):
        scripts=json.loads(source('package.json'))['scripts']
        for command in ('dev','preview'):
            words=shlex.split(scripts[command]);self.assertEqual(words[words.index('--host')+1],'127.0.0.1')
        self.assertFalse({'preinstall','install','postinstall','prepare'} & scripts.keys())
        self.assertNotRegex(source('vite.config.ts'),r'(?:host|cors|allowedHosts)\s*:\s*true')

    def test_production_webview_is_private_and_capability_is_event_only(self):
        config=json.loads(source('src-tauri/tauri.conf.json'))
        self.assertTrue(all(w.get('incognito') is True for w in config['app']['windows']))
        self.assertTrue(all(w.get('generalAutofillEnabled') is False for w in config['app']['windows']))
        self.assertIs(config['app']['security']['freezePrototype'],True)
        csp=config['app']['security']['csp']
        self.assertNotIn("'unsafe-eval'",csp)
        self.assertNotIn('connect-src *',csp)
        self.assertIn('connect-src ipc: http://ipc.localhost',csp)
        permissions=json.loads(source('src-tauri/capabilities/main.json'))['permissions']
        self.assertEqual(set(permissions),{'core:event:allow-listen','core:event:allow-unlisten'})

    def test_native_driver_is_explicit_and_test_only(self):
        text=source('src/test/native-bridge.ts')
        self.assertIn('process.env.QUIETKEY_NATIVE_TEST_BINARY',text)
        self.assertIn('if (!binary)',text)
        self.assertIn('throw new Error',text)
        self.assertIn('"--ignored"',text);self.assertIn('"--exact"',text)
        self.assertIn('stdio_tests::real_rust_stdio_driver',text)
        self.assertNotRegex(text,r'shell\s*:\s*true|console\.(?:log|error)')
        self.assertRegex(source('src-tauri/src/lib.rs'),r'#\[cfg\(test\)\]\s*mod stdio_tests;')
        self.assertIn('#[ignore',source('src-tauri/src/stdio_tests.rs'))
        self.assertIn('maxWorkers: 1',source('vitest.native.config.ts'))
        self.assertIn('src/test/native-ui.verify.tsx',source('vitest.native.config.ts'))

    def test_standard_toolchain_precedes_optional_workspace_fallback(self):
        text=source('scripts/env.sh')
        self.assertLess(text.index('command -v cargo'),text.index('.quietkey-recovery-tools'))
        self.assertIn('${CARGO_HOME:-$HOME/.cargo}',text)
        for name in ('scripts/env.sh','scripts/linux-env.sh','scripts/package-source.py','scripts/license-inventory.py'):
            value=source(name)
            self.assertNotRegex(value,r'/workspace/scratch/[A-Za-z0-9_-]+/')
            self.assertNotRegex(value,r'NODE_TLS_REJECT_UNAUTHORIZED\s*=\s*0|GIT_SSL_NO_VERIFY\s*=\s*(?:1|true)|WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS')


if __name__=='__main__': unittest.main(verbosity=2)
