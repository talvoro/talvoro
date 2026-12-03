import type { ParseKeys } from "i18next";
import { z } from "zod";

import {
  LLM_PROVIDERS,
  type LlmCredentialsFormValues,
  MAX_API_KEY_CHARS,
  MAX_BASE_URL_CHARS,
  MAX_MODEL_CHARS,
} from "@/lib/llm-credentials";

/**
 * The AI provider form (spec §7.9). The browser checks presence and length; the API validates the
 * base URL and answers with error codes the form translates. Whether the key is required depends
 * on the stored configuration, so the page checks it on submit (`keyRule`). Messages are
 * translation keys.
 */
export const aiSettingsSchema = z.object({
  provider: z.enum(LLM_PROVIDERS),
  base_url: z.string().max(MAX_BASE_URL_CHARS, { error: "errors.fields.base_url.invalid" satisfies ParseKeys }),
  model: z
    .string()
    .trim()
    .min(1, { error: "settings.ai.validation.modelRequired" satisfies ParseKeys })
    .max(MAX_MODEL_CHARS, { error: "errors.fields.model.invalid_length" satisfies ParseKeys }),
  embedding_model: z
    .string()
    .trim()
    .max(MAX_MODEL_CHARS, { error: "errors.fields.model.invalid_length" satisfies ParseKeys }),
  api_key: z.string().max(MAX_API_KEY_CHARS, { error: "errors.fields.api_key.invalid_length" satisfies ParseKeys }),
}) satisfies z.ZodType<LlmCredentialsFormValues>;
