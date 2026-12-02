-- Logo da empresa (02/12/2026, pedido do dono): cada empresa (Astral Wave…) tem o seu logo no cartão de
-- Empresas; o pessoal usa a foto de perfil. Data URL de imagem reduzida no navegador.
-- Idempotente: pode rodar de novo sem efeito. Escrita à mão, como a 0001 a 0004.
ALTER TABLE "empresas" ADD COLUMN IF NOT EXISTS "logo" text;
