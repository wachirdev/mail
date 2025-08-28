import React, { HTMLAttributes } from 'react';
import { cn } from '@/utils/cn';

interface CardProps extends HTMLAttributes<HTMLDivElement> {
  variant?: 'default' | 'elevated' | 'bordered';
}

interface CardHeaderProps extends HTMLAttributes<HTMLDivElement> {}

interface CardContentProps extends HTMLAttributes<HTMLDivElement> {}

interface CardFooterProps extends HTMLAttributes<HTMLDivElement> {}

export function Card({
  variant = 'default',
  className,
  children,
  ...props
}: CardProps) {
  const baseClasses = 'bg-white rounded-lg shadow-sm';

  const variantClasses = {
    default: 'border border-gray-200',
    elevated: 'border border-gray-200 shadow-lg',
    bordered: 'border-2 border-gray-300',
  };

  const classes = cn(baseClasses, variantClasses[variant], className);

  return (
    <div className={classes} {...props}>
      {children}
    </div>
  );
}

export function CardHeader({
  className,
  children,
  ...props
}: CardHeaderProps) {
  const classes = cn('px-6 py-4 border-b border-gray-200', className);

  return (
    <div className={classes} {...props}>
      {children}
    </div>
  );
}

export function CardContent({
  className,
  children,
  ...props
}: CardContentProps) {
  const classes = cn('px-6 py-4', className);

  return (
    <div className={classes} {...props}>
      {children}
    </div>
  );
}

export function CardFooter({
  className,
  children,
  ...props
}: CardFooterProps) {
  const classes = cn('px-6 py-4 border-t border-gray-200 bg-gray-50 rounded-b-lg', className);

  return (
    <div className={classes} {...props}>
      {children}
    </div>
  );
}
