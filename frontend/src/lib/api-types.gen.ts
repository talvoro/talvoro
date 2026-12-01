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
    "/v1/auth/sessions": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Sign in.
         * @description Organization slug, email, and password. On success the response sets the
         *     `__Host-talvoro_session` cookie (`HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`, no `Domain`).
         *     Every credential failure gets the same `401 invalid-credentials`. The request must carry
         *     `Origin` equal to the public origin.
         */
        post: operations["createSession"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/auth/sessions/current": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /**
         * Sign out.
         * @description Ends the current session and clears the cookie. Without a valid session it still returns
         *     `204` and clears the cookie. The request must carry `Origin` equal to the public origin.
         */
        delete: operations["deleteCurrentSession"];
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/business-units": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List business units.
         * @description The units the caller can read, by name. Owners and admins see every unit; members see the
         *     units of their memberships. `include_archived=true` needs `business_units.manage`.
         */
        get: operations["listBusinessUnits"];
        put?: never;
        /**
         * Create a business unit.
         * @description Needs `business_units.manage`. A missing `currency_code` or `distance_unit` takes the
         *     default of the country's Country Pack; `tax_id` is validated and normalized by that pack.
         */
        post: operations["createBusinessUnit"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/business-units/{business_unit_id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * A business unit.
         * @description Needs `business_unit.read` in the unit. An archived unit is visible only with
         *     `business_units.manage`.
         */
        get: operations["getBusinessUnit"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /**
         * Update a business unit.
         * @description Needs `business_units.manage`. Any field may change; missing fields keep their values.
         */
        patch: operations["updateBusinessUnit"];
        trace?: never;
    };
    "/v1/business-units/{business_unit_id}/archive": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Archive a business unit.
         * @description Needs `business_units.manage`. Archived units are hidden from the switcher and refuse new
         *     memberships; their data is kept. Archiving an archived unit changes nothing.
         */
        post: operations["archiveBusinessUnit"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/business-units/{business_unit_id}/unarchive": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /**
         * Unarchive a business unit.
         * @description Needs `business_units.manage`. Unarchiving an active unit changes nothing.
         */
        post: operations["unarchiveBusinessUnit"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/countries": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * List countries.
         * @description Every officially assigned ISO 3166-1 alpha-2 code with its country pack, default currency
         *     and distance unit, and the kind of tax ID an organization has there. Needs no credential.
         */
        get: operations["listCountries"];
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
    "/v1/me": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The signed-in user.
         * @description The user, their organization, the business units they can read, their permissions, and the
         *     build's edition.
         */
        get: operations["getMe"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/organization": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The organization.
         * @description The caller's organization. Every signed-in user holds `organization.read`.
         */
        get: operations["getOrganization"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /**
         * Rename the organization.
         * @description Needs `organization.manage`. The slug cannot change.
         */
        patch: operations["updateOrganization"];
        trace?: never;
    };
    "/v1/roles": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /**
         * The role matrix.
         * @description The built-in organization roles, business unit roles, and the permissions each holds.
         *     Read-only: roles cannot be edited. `client_reviewer` is listed in both editions and marked
         *     `enterprise`. Needs `roles.read`.
         */
        get: operations["getRoleMatrix"];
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
        /** @description A business unit's branding. Every member is optional; unknown members are rejected. */
        BrandingConfigBody: {
            /** @description A color as `#RRGGBB`. */
            accent_color?: string;
            /** @description 1 to 120 characters. */
            display_name?: string;
        };
        /** @description A business unit. */
        BusinessUnitBody: {
            archived: boolean;
            /** Format: date-time */
            archived_at?: string | null;
            branding_config: components["schemas"]["BrandingConfigBody"];
            /** @description ISO 3166-1 alpha-2. Selects the Country Pack. */
            country_code: string;
            /** Format: date-time */
            created_at: string;
            /** @description ISO 4217. */
            currency_code: string;
            distance_unit: components["schemas"]["DistanceUnitName"];
            /** Format: uuid */
            id: string;
            /** @description `true` when the unit is an RPO agency's external client. */
            is_external_client: boolean;
            name: string;
            /**
             * @description The organization tax ID for the country (EIN, VAT number, CNPJ, …), normalized, or
             *     `null`.
             */
            tax_id?: string | null;
        };
        /** @description Business units the caller can read. */
        BusinessUnitList: {
            /** @description By name. */
            business_units: components["schemas"]["BusinessUnitBody"][];
        };
        /** @description A business unit role. */
        BusinessUnitRoleInfo: {
            /** @description The edition that can assign it: `enterprise` for `client_reviewer`. */
            edition: components["schemas"]["EditionName"];
            id: components["schemas"]["BusinessUnitRoleName"];
        };
        /**
         * @description A business unit membership role.
         * @enum {string}
         */
        BusinessUnitRoleName: "recruiter" | "hiring_manager" | "interviewer" | "client_reviewer";
        /** @description One readiness check result. It never carries the failure's cause. */
        Check: {
            /** @description The dependency checked: `database`, `migrations`, or `storage` (when configured). */
            name: string;
            status: components["schemas"]["CheckStatus"];
        };
        /** @enum {string} */
        CheckStatus: "pass" | "fail";
        /** @description One country's pack, regional defaults, and organization tax ID kind. */
        Country: {
            /** @description ISO 3166-1 alpha-2, such as `BR`. */
            code: string;
            /** @description The default ISO 4217 currency of a new business unit, such as `BRL`. */
            currency_code: string;
            /** @description The default distance unit of a new business unit. */
            distance_unit: components["schemas"]["DistanceUnitName"];
            organization_tax_id_kind?: null | components["schemas"]["TaxIdKindInfo"];
            /** @description The country pack that holds the country's rules: `us`, `eu`, `br`, or `generic`. */
            pack_id: string;
        };
        /** @description Every officially assigned ISO 3166-1 alpha-2 code with its pack and defaults. */
        CountryList: {
            /** @description In alphabetical order of `code`. */
            countries: components["schemas"]["Country"][];
        };
        /** @description A new business unit. */
        CreateBusinessUnit: {
            branding_config?: null | components["schemas"]["BrandingConfigBody"];
            /** @description ISO 3166-1 alpha-2, uppercase. */
            country_code: string;
            /** @description ISO 4217. Defaults to the country's currency. */
            currency_code?: string | null;
            distance_unit?: null | components["schemas"]["DistanceUnitName"];
            /** @description Default `false`. */
            is_external_client?: boolean | null;
            /**
             * @description 1 to 120 characters after trimming; unique per organization, case-insensitively, among
             *     active units.
             */
            name: string;
            /** @description The organization tax ID of the country, validated by its Country Pack. */
            tax_id?: string | null;
        };
        /**
         * @description A distance unit.
         * @enum {string}
         */
        DistanceUnitName: "km" | "mi";
        /**
         * @description The build's edition.
         * @enum {string}
         */
        EditionName: "community" | "enterprise";
        /** @description One invalid field in a `validation-failed` response. */
        FieldError: {
            /**
             * @description A stable code the frontend translates, such as `tax_id.invalid_checksum`. Absent when the
             *     error has none.
             */
            code?: string;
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
         * @description The signed-in user, their organization, the business units they can read, and their
         *     permissions.
         */
        Me: {
            business_units: components["schemas"]["MeBusinessUnit"][];
            edition: components["schemas"]["EditionName"];
            organization: components["schemas"]["MeOrganization"];
            permissions: components["schemas"]["MePermissions"];
            user: components["schemas"]["MeUser"];
        };
        /** @description A business unit the signed-in user can read. */
        MeBusinessUnit: {
            archived: boolean;
            /** @description ISO 3166-1 alpha-2. */
            country_code: string;
            /** @description ISO 4217. */
            currency_code: string;
            distance_unit: components["schemas"]["DistanceUnitName"];
            /** Format: uuid */
            id: string;
            is_external_client: boolean;
            name: string;
            role?: null | components["schemas"]["BusinessUnitRoleName"];
        };
        /** @description The signed-in user's organization. */
        MeOrganization: {
            /** Format: uuid */
            id: string;
            name: string;
            slug: string;
        };
        /** @description The signed-in user's permissions. */
        MePermissions: {
            /** @description Permissions per business unit ID, such as `jobs.read`. */
            business_units: {
                [key: string]: string[];
            };
            /** @description Organization-wide permissions, such as `organization.read`. */
            organization: string[];
        };
        /** @description The signed-in user. */
        MeUser: {
            display_name: string;
            email: string;
            /** Format: uuid */
            id: string;
            org_role: components["schemas"]["OrgRoleName"];
        };
        /**
         * @description An organization role.
         * @enum {string}
         */
        OrgRoleName: "owner" | "admin" | "member";
        /** @description The caller's organization. */
        Organization: {
            /** Format: date-time */
            created_at: string;
            /** Format: uuid */
            id: string;
            name: string;
            /** @description Fixed at creation. */
            slug: string;
        };
        /** @description An organization role. */
        OrganizationRoleInfo: {
            id: components["schemas"]["OrgRoleName"];
        };
        /** @description One row of the matrix. */
        PermissionInfo: {
            /** @description The API key grants that hold it: `admin`, or a business unit role in its unit. */
            api_key_grants: string[];
            /**
             * @description The business unit roles whose holders get it: organization-wide for an organization
             *     permission, in the membership's unit for a business unit permission.
             */
            business_unit_roles: components["schemas"]["BusinessUnitRoleName"][];
            /** @description Such as `jobs.read`. */
            id: string;
            /**
             * @description For an organization permission, the organization roles that hold it (`member`: a member
             *     without any membership). For a business unit permission, the organization roles that
             *     hold it in every unit.
             */
            organization_roles: components["schemas"]["OrgRoleName"][];
            scope: components["schemas"]["PermissionScope"];
        };
        /**
         * @description Where a permission is checked.
         * @enum {string}
         */
        PermissionScope: "organization" | "business_unit";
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
        /** @description The built-in roles and what each may do. The same in both editions. */
        RoleMatrix: {
            /** @description One per membership, for `member` users only. */
            business_unit_roles: components["schemas"]["BusinessUnitRoleInfo"][];
            /** @description One per user. */
            organization_roles: components["schemas"]["OrganizationRoleInfo"][];
            /** @description Every permission, in a fixed order. */
            permissions: components["schemas"]["PermissionInfo"][];
        };
        /** @description Sign-in credentials. */
        SignInRequest: {
            /** @description Compared case-insensitively after trimming. */
            email: string;
            /** @description The organization's slug, as the user types it. */
            organization_slug: string;
            /** @description Not trimmed. */
            password: string;
        };
        /** @description A kind of tax ID. */
        TaxIdKindInfo: {
            /** @description The stable ID: `ein`, `vat`, `cnpj`, or `tax_id`. */
            id: string;
            /** @description The `en-US` label, such as `EIN`, `VAT number`, or `CNPJ`. */
            label: string;
        };
        /** @description Changes to a business unit. Every member is optional; a missing member keeps its value. */
        UpdateBusinessUnit: {
            /** @description Replaces the whole branding object. */
            branding_config?: components["schemas"]["BrandingConfigBody"];
            /**
             * @description Changing the country re-validates the tax ID under the new country; it does not change
             *     the currency or the distance unit.
             */
            country_code?: string;
            currency_code?: string;
            distance_unit?: components["schemas"]["DistanceUnitName"];
            /** @description Setting `false` while the unit has `client_reviewer` members is `409 conflict`. */
            is_external_client?: boolean;
            name?: string;
            /** @description `null` removes the tax ID. */
            tax_id?: string | null;
        };
        /** @description The fields of the organization that may change. The slug never changes. */
        UpdateOrganization: {
            /** @description 1 to 120 characters after trimming. */
            name: string;
        };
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
    createSession: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SignInRequest"];
            };
        };
        responses: {
            /** @description Signed in. The session cookie is set. */
            200: {
                headers: {
                    /** @description The `__Host-talvoro_session` cookie. */
                    "Set-Cookie"?: string;
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Me"];
                };
            };
            /** @description Invalid Credentials: the organization, email, or password is incorrect, or the user is deactivated. One body for every cause. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description CSRF Rejected: `Origin` is missing or not the public origin. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Validation Failed: a field is missing or has the wrong type. */
            422: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Rate Limited: too many failed sign-ins for this organization and email, or from this address. The password was not checked. */
            429: {
                headers: {
                    /** @description Seconds until the limit resets. */
                    "Retry-After"?: number;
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
        };
    };
    deleteCurrentSession: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Signed out, or there was no session. The cookie is cleared. */
            204: {
                headers: {
                    /** @description Clears the `__Host-talvoro_session` cookie. */
                    "Set-Cookie"?: string;
                    [name: string]: unknown;
                };
                content?: never;
            };
            /** @description CSRF Rejected: `Origin` is missing or not the public origin. The session is kept. */
            403: {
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
        };
    };
    listBusinessUnits: {
        parameters: {
            query?: {
                /** @description Include archived units. Needs `business_units.manage`. */
                include_archived?: boolean;
            };
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The business units the caller can read. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BusinessUnitList"];
                };
            };
            /** @description Malformed Request: a query parameter has the wrong type. */
            400: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: `include_archived=true` without `business_units.manage`. */
            403: {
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
        };
    };
    createBusinessUnit: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["CreateBusinessUnit"];
            };
        };
        responses: {
            /** @description The new business unit. */
            201: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BusinessUnitBody"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `business_units.manage`; or CSRF Rejected: `Origin` is missing or not the public origin. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Conflict: another active business unit has this name. */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Validation Failed. Codes: `name.invalid_length`, `country_code.unknown`, `currency_code.unknown`, `tax_id.unsupported_kind`, `tax_id.invalid_format`, `tax_id.invalid_checksum`, `tax_id.invalid_value`, `branding_config.display_name.invalid_length`, `branding_config.accent_color.invalid_format`; or a field is missing, unknown, or of the wrong type. */
            422: {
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
        };
    };
    getBusinessUnit: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The business unit's ID. */
                business_unit_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The business unit. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BusinessUnitBody"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the caller may not read this unit. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Not Found: no such unit in the caller's organization, or it is archived and the caller lacks `business_units.manage`. */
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
        };
    };
    updateBusinessUnit: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The business unit's ID. */
                business_unit_id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateBusinessUnit"];
            };
        };
        responses: {
            /** @description The business unit after the change. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BusinessUnitBody"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `business_units.manage`; or CSRF Rejected: `Origin` is missing or not the public origin. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Not Found: no such unit in the caller's organization. */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Conflict: another active business unit has this name, or `is_external_client` becomes `false` while the unit has `client_reviewer` members. */
            409: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Validation Failed, with the codes of `createBusinessUnit`. A country change re-validates the stored tax ID. */
            422: {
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
        };
    };
    archiveBusinessUnit: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The business unit's ID. */
                business_unit_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The archived business unit. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BusinessUnitBody"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `business_units.manage`; or CSRF Rejected: `Origin` is missing or not the public origin. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Not Found: no such unit in the caller's organization. */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Conflict: it is the organization's last active business unit. */
            409: {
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
        };
    };
    unarchiveBusinessUnit: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                /** @description The business unit's ID. */
                business_unit_id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The active business unit. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["BusinessUnitBody"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `business_units.manage`; or CSRF Rejected: `Origin` is missing or not the public origin. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Not Found: no such unit in the caller's organization. */
            404: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Conflict: another active business unit has its name. */
            409: {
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
        };
    };
    listCountries: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description Every assigned country, in alphabetical order of code. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["CountryList"];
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
    getMe: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The signed-in user. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Me"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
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
        };
    };
    getOrganization: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The caller's organization. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Organization"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `organization.read`. */
            403: {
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
        };
    };
    updateOrganization: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["UpdateOrganization"];
            };
        };
        responses: {
            /** @description The organization after the change. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Organization"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `organization.manage`; or CSRF Rejected: `Origin` is missing or not the public origin. */
            403: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Validation Failed: `name` is not 1 to 120 characters (`name.invalid_length`), or a field is missing, unknown, or of the wrong type. */
            422: {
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
        };
    };
    getRoleMatrix: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            /** @description The role matrix. */
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["RoleMatrix"];
                };
            };
            /** @description Unauthenticated: no session, or it expired or ended. */
            401: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/problem+json": components["schemas"]["ProblemDetails"];
                };
            };
            /** @description Forbidden: the role lacks `roles.read` (a member whose memberships are all `client_reviewer`). */
            403: {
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
        };
    };
}
