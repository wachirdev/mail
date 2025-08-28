'use client';

import React, { createContext, useContext, useEffect, useState, ReactNode } from 'react';
import { BrandingConfig } from '@/types';
import { config } from '@/utils/config';
import { useAuth } from './AuthContext';

interface BrandingContextType {
  branding: BrandingConfig;
  updateBranding: (newBranding: Partial<BrandingConfig>) => void;
  resetBranding: () => void;
  isLoading: boolean;
}

const BrandingContext = createContext<BrandingContextType | undefined>(undefined);

interface BrandingProviderProps {
  children: ReactNode;
}

export function BrandingProvider({ children }: BrandingProviderProps) {
  const { organization, isAuthenticated } = useAuth();
  const [branding, setBranding] = useState<BrandingConfig>({
    primaryColor: config.defaultPrimaryColor,
    secondaryColor: config.defaultSecondaryColor,
    brandName: config.defaultBrandName,
    logoUrl: undefined,
    customCss: undefined,
  });
  const [isLoading, setIsLoading] = useState(false);

  // Update branding when organization changes
  useEffect(() => {
    if (organization && isAuthenticated) {
      setBranding({
        primaryColor: organization.primary_color || config.defaultPrimaryColor,
        secondaryColor: organization.secondary_color || config.defaultSecondaryColor,
        brandName: organization.name || config.defaultBrandName,
        logoUrl: organization.logo_url,
        customCss: undefined, // This could come from organization settings
      });
    } else {
      // Reset to defaults when not authenticated
      setBranding({
        primaryColor: config.defaultPrimaryColor,
        secondaryColor: config.defaultSecondaryColor,
        brandName: config.defaultBrandName,
        logoUrl: undefined,
        customCss: undefined,
      });
    }
  }, [organization, isAuthenticated]);

  // Apply branding to CSS custom properties
  useEffect(() => {
    if (typeof document !== 'undefined') {
      document.documentElement.style.setProperty('--primary-color', branding.primaryColor);
      document.documentElement.style.setProperty('--secondary-color', branding.secondaryColor);
    }
  }, [branding.primaryColor, branding.secondaryColor]);

  const updateBranding = (newBranding: Partial<BrandingConfig>) => {
    setBranding(prev => ({ ...prev, ...newBranding }));
  };

  const resetBranding = () => {
    if (organization) {
      setBranding({
        primaryColor: organization.primary_color || config.defaultPrimaryColor,
        secondaryColor: organization.secondary_color || config.defaultSecondaryColor,
        brandName: organization.name || config.defaultBrandName,
        logoUrl: organization.logo_url,
        customCss: undefined,
      });
    } else {
      setBranding({
        primaryColor: config.defaultPrimaryColor,
        secondaryColor: config.defaultSecondaryColor,
        brandName: config.defaultBrandName,
        logoUrl: undefined,
        customCss: undefined,
      });
    }
  };

  const value: BrandingContextType = {
    branding,
    updateBranding,
    resetBranding,
    isLoading,
  };

  return (
    <BrandingContext.Provider value={value}>
      {children}
    </BrandingContext.Provider>
  );
}

export function useBranding() {
  const context = useContext(BrandingContext);
  if (context === undefined) {
    throw new Error('useBranding must be used within a BrandingProvider');
  }
  return context;
}
