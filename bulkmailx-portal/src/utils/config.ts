// Configuration utility for environment variables and constants

export const config = {
  // API Configuration
  apiUrl: process.env.NEXT_PUBLIC_API_URL || 'http://localhost:8000',
  apiBaseUrl: process.env.NEXT_PUBLIC_API_BASE_URL || 'http://localhost:8000/api',

  // Environment
  isDevelopment: process.env.NODE_ENV === 'development',
  isProduction: process.env.NODE_ENV === 'production',

  // Default Branding
  defaultPrimaryColor: process.env.NEXT_PUBLIC_DEFAULT_PRIMARY_COLOR || '#3b82f6',
  defaultSecondaryColor: process.env.NEXT_PUBLIC_DEFAULT_SECONDARY_COLOR || '#1d4ed8',
  defaultBrandName: process.env.NEXT_PUBLIC_DEFAULT_BRAND_NAME || 'BulkMailX',

  // Feature Flags
  enableAnalytics: true,
  enableTemplates: true,
  enableCampaigns: true,
  enableContacts: true,
} as const;

// API endpoint builders
export const apiEndpoints = {
  auth: {
    login: () => `${config.apiBaseUrl}/auth/login`,
    register: () => `${config.apiBaseUrl}/auth/register`,
    me: () => `${config.apiBaseUrl}/auth/me`,
    logout: () => `${config.apiBaseUrl}/auth/logout`,
  },
  campaigns: {
    list: () => `${config.apiBaseUrl}/campaigns`,
    create: () => `${config.apiBaseUrl}/campaigns`,
    get: (id: string) => `${config.apiBaseUrl}/campaigns/${id}`,
    update: (id: string) => `${config.apiBaseUrl}/campaigns/${id}`,
    delete: (id: string) => `${config.apiBaseUrl}/campaigns/${id}`,
    send: (id: string) => `${config.apiBaseUrl}/campaigns/${id}/send`,
  },
  contacts: {
    list: () => `${config.apiBaseUrl}/contacts`,
    create: () => `${config.apiBaseUrl}/contacts`,
    get: (id: string) => `${config.apiBaseUrl}/contacts/${id}`,
    update: (id: string) => `${config.apiBaseUrl}/contacts/${id}`,
    delete: (id: string) => `${config.apiBaseUrl}/contacts/${id}`,
  },
  templates: {
    list: () => `${config.apiBaseUrl}/templates`,
    create: () => `${config.apiBaseUrl}/templates`,
    get: (id: string) => `${config.apiBaseUrl}/templates/${id}`,
    update: (id: string) => `${config.apiBaseUrl}/templates/${id}`,
    delete: (id: string) => `${config.apiBaseUrl}/templates/${id}`,
  },
  analytics: {
    campaign: (id: string) => `${config.apiBaseUrl}/analytics/campaigns/${id}`,
    overview: () => `${config.apiBaseUrl}/analytics/overview`,
  },
} as const;
