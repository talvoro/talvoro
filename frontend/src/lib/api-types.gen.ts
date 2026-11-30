// Generated from openapi/openapi.json by `pnpm --dir frontend generate:api`. Do not edit by hand.

export interface paths {
    "/healthz": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Liveness: the process is up.
         * @description Checks no dependency.
         */
        get: operations["getLiveness"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/openapi.json": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * This OpenAPI document.
         * @description The same bytes as `ats-api openapi` prints and the committed `openapi/openapi.json`.
         */
        get: operations["getOpenApiDocument"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/readyz": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Readiness: the database, the migrations, and the object store are ready.
         * @description The checks run concurrently, each with its own timeout. `storage` runs when configured.
         */
        get: operations["getReadiness"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/files/{token}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * Download a file through a signed URL.
         * @description Always an attachment with the canonical media type. Served by the local storage backend only.
         */
        get: operations["downloadFile"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** @description One readiness check result. It never carries the failure's cause. */
        Check: {
            /** @description The dependency checked: `database`, `migrations`, or `storage` (when configured). */
            name: string;
            status: components["schemas"]["CheckStatus"];
        };
        /** @enum {string} */
        CheckStatus: "pass" | "fail";
        /** @description One invalid field in a `validation-failed` response. */
        FieldError: {
            /** @description `en-US`, safe to show to an end user. Never echoes the submitted value. */
            message: string;
            /** @description JSON Pointer (RFC 6901) to the field in the request body. `""` is the whole body. */
            pointer: string;
        };
        /**
         * Format: binary
         * @description The file's bytes.
         */
        FileContent: string;
        /** @enum {string} */
        LiveStatus: "ok";
        /** @description The `/healthz` body. */
        Liveness: {
            status: components["schemas"]["LiveStatus"];
        };
        /**
         * @description An RFC 7807 Problem Details body: the body of every error response
         *     (`application/problem+json`).
         */
        ProblemDetails: {
            /** @description The readiness check results. Only on `not-ready`. */
            checks?: components["schemas"]["Check"][];
            /** @description An `en-US` explanation that is safe to show to an end user. */
            detail: string;
            /** @description The invalid fields. Only on `validation-failed`. */
            errors?: components["schemas"]["FieldError"][];
            /** @description The request path. */
            instance?: string;
            /**
             * Format: int32
             * @description The HTTP status code.
             */
            status: number;
            /** @description A short, fixed summary of the problem type. */
            title: string;
            /** @description The request ID, also sent in the `x-request-id` response header. */
            trace_id?: string;
            /** @description A stable URI that identifies the problem type, such as `urn:talvoro:problem:not-found`. */
            type: string;
        };
        /** @description The `/readyz` body when every check passes. */
        Readiness: {
            checks: components["schemas"]["Check"][];
            status: components["schemas"]["ReadyStatus"];
        };
        /** @enum {string} */
        ReadyStatus: "ready";
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    getLiveness: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The process is up. No dependency is checked. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Liveness"];
                };
            };
            /** @description Internal Error: the server could not complete the request. */
            500: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
        };
    };
    getOpenApiDocument: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description This OpenAPI 3.1 document. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": Record<string, never>;
                };
            };
            /** @description Internal Error: the server could not complete the request. */
            500: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
        };
    };
    getReadiness: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The database answers, every embedded migration is applied, and the object store (when configured) is reachable. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Readiness"];
                };
            };
            /** @description Internal Error: the server could not complete the request. */
            500: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Not Ready: a check failed. `checks` lists each check's result, never its cause. */
            503: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
        };
    };
    downloadFile: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The download token of a signed URL. */
                token: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The file, as an attachment with the canonical media type of its kind. */
            200: {
                headers: {
                    /** @description Always `attachment`. */
                    "Content-Disposition"?: string;
                    [name: string]: unknown;
                };
                content: {
                    "application/pdf": components["schemas"]["FileContent"];
                    "application/vnd.openxmlformats-officedocument.wordprocessingml.document": components["schemas"]["FileContent"];
                    "audio/ogg": components["schemas"]["FileContent"];
                    "image/jpeg": components["schemas"]["FileContent"];
                    "image/png": components["schemas"]["FileContent"];
                };
            };
            /** @description Not Found: the token is malformed, tampered with, expired, or unknown, or the file was erased. These cases are indistinguishable. */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Internal Error: the server could not complete the request. */
            500: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Service Unavailable: object storage is not configured. */
            503: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
        };
    };
}
