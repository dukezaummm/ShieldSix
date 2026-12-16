import assert from "node:assert/strict";
import test from "node:test";
import { crashCodeExplanation } from "../src/crash-code-details.ts";
import { en } from "../src/i18n/en.ts";
import { pt } from "../src/i18n/pt.ts";

test("shows localized, cause-neutral explanations for the three requested codes", () => {
  for (const code of ["0xc0000005", "0x887a0005", "0x887a0006"]) {
    assert.equal(crashCodeExplanation(code.toUpperCase(), pt.crash.codeDetails, pt.crash.codes), pt.crash.codeDetails[code]);
    assert.equal(crashCodeExplanation(code.toUpperCase(), en.crash.codeDetails, en.crash.codes), en.crash.codeDetails[code]);
  }
});

test("uses a neutral localized fallback for an unknown code", () => {
  assert.equal(crashCodeExplanation("0xdeadbeef", pt.crash.codeDetails, pt.crash.codes), pt.crash.codeDetails.unknown);
  assert.equal(crashCodeExplanation("0xdeadbeef", en.crash.codeDetails, en.crash.codes), en.crash.codeDetails.unknown);
  assert.equal(crashCodeExplanation("0xc0000409", pt.crash.codeDetails, pt.crash.codes), null);
  assert.equal(crashCodeExplanation(null, pt.crash.codeDetails, pt.crash.codes), null);
});
