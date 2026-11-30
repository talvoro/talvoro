import { useState } from "react";

import { zodResolver } from "@hookform/resolvers/zod";
import { type DefaultValues, type FieldValues, useForm } from "react-hook-form";
import type { z } from "zod";

/**
 * A `react-hook-form` form validated by a `zod` schema that sends nothing (spec section 3): a
 * valid submit only reveals the "not available yet" notice. Real authentication comes later.
 */
export function useShellForm<TValues extends FieldValues>(
  schema: z.ZodType<TValues, TValues>,
  defaultValues: DefaultValues<TValues>,
) {
  const [submitted, setSubmitted] = useState(false);
  const form = useForm<TValues>({ resolver: zodResolver(schema), defaultValues });

  const onSubmit = form.handleSubmit(
    () => setSubmitted(true),
    () => setSubmitted(false),
  );

  return { form, submitted, onSubmit };
}
