module.exports = ({ config }) => {
  if (process.env.PAGES_BASE_URL) config.experiments.baseUrl = process.env.PAGES_BASE_URL;
  return config;
};
